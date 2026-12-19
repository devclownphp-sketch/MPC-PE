#include "stdafx.h"
#include "StreamClient.h"
#include "StreamLogger.h"
#include "rapidjsonHelper.h"
#include "DSUtil/FileHandle.h"
#include "DSUtil/UrlParser.h"
#include "ExtLib/rapidjson/include/rapidjson/stringbuffer.h"
#include "ExtLib/rapidjson/include/rapidjson/writer.h"
#include <WinInet.h>

namespace
{
	struct HandshakeHandles {
		HANDLE hProcess = nullptr;
		HANDLE hStdinWrite = nullptr;
		HANDLE hStdoutRead = nullptr;
		CStringW bridgeUrl;
		CStringW controlUrl;
		CStringW controlToken;
		StreamMetadataInfo meta;
	};

	void CloseProcessHandles(HANDLE& hProcess, HANDLE& hStdinWrite, HANDLE& hStdoutRead, bool terminate)
	{
		if (hStdinWrite) {
			::CloseHandle(hStdinWrite);
			hStdinWrite = nullptr;
		}
		if (hStdoutRead) {
			::CloseHandle(hStdoutRead);
			hStdoutRead = nullptr;
		}
		if (hProcess) {
			if (terminate) {
				::TerminateProcess(hProcess, 1);
			} else {
				::WaitForSingleObject(hProcess, 1000);
			}
			::CloseHandle(hProcess);
			hProcess = nullptr;
		}
	}

	void ParseExtraHeaders(
		const CStringW& authHeader,
		const CStringW& extraHeaders,
		std::vector<std::pair<CStringA, CStringA>>& outPairs)
	{
		CStringW trimmedAuth(authHeader);
		trimmedAuth.Trim();
		if (!trimmedAuth.IsEmpty()) {
			outPairs.emplace_back(CStringA("Authorization"), WStrToUTF8(trimmedAuth));
		}

		CStringW remaining(extraHeaders);
		int pos = 0;
		while (pos < remaining.GetLength()) {
			CStringW line = remaining.Tokenize(L"\r\n", pos);
			line.Trim();
			if (line.IsEmpty()) {
				continue;
			}
			const int colon = line.Find(L':');
			if (colon > 0) {
				CStringW k = line.Left(colon);
				CStringW v = line.Mid(colon + 1);
				k.Trim();
				v.Trim();
				if (!k.IsEmpty() && !v.IsEmpty()) {
					outPairs.emplace_back(WStrToUTF8(k), WStrToUTF8(v));
				}
			} else {
				outPairs.emplace_back(CStringA("Cookie"), WStrToUTF8(line));
			}
		}
	}

	CStringA BuildLaunchJson(
		const CStringW& url,
		const CStringW& authHeader,
		const CStringW& extraHeaders,
		const CStringW& filenameHint,
		bool probeOnly,
		ULONGLONG maxRxBytesPerSec,
		bool ytDlpEnabled,
		const CStringW& ytDlpPath)
	{
		rapidjson::StringBuffer sb;
		rapidjson::Writer<rapidjson::StringBuffer> w(sb);
		w.StartObject();

		const CStringA urlUtf8 = WStrToUTF8(url);
		w.Key("url");
		w.String(urlUtf8.GetString(), urlUtf8.GetLength());

		if (probeOnly) {
			w.Key("probe_only");
			w.Bool(true);
		}
		if (ytDlpEnabled) {
			w.Key("yt_dlp_enabled");
			w.Bool(true);
		}
		if (!ytDlpPath.IsEmpty()) {
			const CStringA ydUtf8 = WStrToUTF8(ytDlpPath);
			w.Key("yt_dlp_path");
			w.String(ydUtf8.GetString(), ydUtf8.GetLength());
		}

		std::vector<std::pair<CStringA, CStringA>> hdrs;
		ParseExtraHeaders(authHeader, extraHeaders, hdrs);
		if (!hdrs.empty()) {
			w.Key("headers");
			w.StartArray();
			for (const auto& kv : hdrs) {
				w.StartObject();
				w.Key("name");
				w.String(kv.first.GetString(), kv.first.GetLength());
				w.Key("value");
				w.String(kv.second.GetString(), kv.second.GetLength());
				w.EndObject();
			}
			w.EndArray();
		}

		const CStringA hintUtf8 = WStrToUTF8(filenameHint);
		w.Key("filename_hint");
		w.String(hintUtf8.GetString(), hintUtf8.GetLength());

		if (!probeOnly) {
			w.Key("hot_start_min_secs");
			w.Uint64(10);
			w.Key("hot_start_max_secs");
			w.Uint64(100);
			if (maxRxBytesPerSec > 0) {
				w.Key("max_rx_bytes_per_sec");
				w.Uint64(maxRxBytesPerSec);
			}
		}

		w.EndObject();

		CStringA line(sb.GetString(), static_cast<int>(sb.GetSize()));
		line.Append("\n");
		return line;
	}

	bool RunStreamCoreHandshake(
		const CStringW& url,
		const CStringW& authHeader,
		const CStringW& extraHeaders,
		bool probeOnly,
		ULONGLONG maxRxBytesPerSec,
		bool ytDlpEnabled,
		const CStringW& ytDlpPath,
		HandshakeHandles& outResult,
		CStringW& outError,
		const std::atomic<bool>* cancelFlag,
		bool (*parseMetaFn)(const void*, StreamMetadataInfo&))
	{
		const CStringW exePath = CStreamClient::FindStreamCoreExe();
		if (!::PathFileExistsW(exePath)) {
			outError.Format(L"stream-core.exe not found at %s", exePath.GetString());
			StreamLogger::LogAction(L"client", outError);
			return false;
		}

		SECURITY_ATTRIBUTES sa = {};
		sa.nLength = sizeof(sa);
		sa.bInheritHandle = TRUE;

		HANDLE hStdinRead = nullptr;
		HANDLE hStdinWrite = nullptr;
		HANDLE hStdoutRead = nullptr;
		HANDLE hStdoutWrite = nullptr;

		if (!::CreatePipe(&hStdinRead, &hStdinWrite, &sa, 0)) {
			outError = L"Failed to create stdin pipe for stream-core.";
			StreamLogger::LogAction(L"client", outError);
			return false;
		}
		::SetHandleInformation(hStdinWrite, HANDLE_FLAG_INHERIT, 0);

		if (!::CreatePipe(&hStdoutRead, &hStdoutWrite, &sa, 0)) {
			::CloseHandle(hStdinRead);
			::CloseHandle(hStdinWrite);
			outError = L"Failed to create stdout pipe for stream-core.";
			StreamLogger::LogAction(L"client", outError);
			return false;
		}
		::SetHandleInformation(hStdoutRead, HANDLE_FLAG_INHERIT, 0);

		STARTUPINFOW si = {};
		si.cb = sizeof(si);
		si.dwFlags = STARTF_USESTDHANDLES | STARTF_USESHOWWINDOW;
		si.wShowWindow = SW_HIDE;
		si.hStdInput = hStdinRead;
		si.hStdOutput = hStdoutWrite;
		si.hStdError = hStdoutWrite;

		PROCESS_INFORMATION pi = {};
		CStringW cmdLine;
		cmdLine.Format(L"\"%s\"", exePath.GetString());

		const BOOL created = ::CreateProcessW(
			exePath,
			cmdLine.GetBuffer(),
			nullptr,
			nullptr,
			TRUE,
			CREATE_NO_WINDOW,
			nullptr,
			GetProgramDir(),
			&si,
			&pi);
		cmdLine.ReleaseBuffer();

		::CloseHandle(hStdinRead);
		::CloseHandle(hStdoutWrite);

		if (!created) {
			::CloseHandle(hStdinWrite);
			::CloseHandle(hStdoutRead);
			outError.Format(L"Failed to start stream-core.exe (Win32 error %lu).", ::GetLastError());
			StreamLogger::LogAction(L"client", outError);
			return false;
		}
		::CloseHandle(pi.hThread);

		CStringW spawnLog;
		spawnLog.Format(
			L"spawned stream-core pid=%lu probe_only=%s url=%s",
			pi.dwProcessId,
			probeOnly ? L"true" : L"false",
			StreamLogger::RedactUrl(url).GetString());
		StreamLogger::LogAction(L"client", spawnLog);

		const CStringW hint = CStreamClient::ExtractDisplayFilename(url);
		const CStringA payload = BuildLaunchJson(url, authHeader, extraHeaders, hint, probeOnly, maxRxBytesPerSec, ytDlpEnabled, ytDlpPath);
		DWORD written = 0;
		if (!::WriteFile(hStdinWrite, payload.GetString(), static_cast<DWORD>(payload.GetLength()), &written, nullptr)) {
			CloseProcessHandles(pi.hProcess, hStdinWrite, hStdoutRead, true);
			outError = L"Failed to send stream configuration to stream-core.";
			StreamLogger::LogAction(L"client", outError);
			return false;
		}

		CStringA lineBuf;
		const ULONGLONG deadline = ::GetTickCount64() + 45000ULL;
		bool gotLine = false;
		while (::GetTickCount64() < deadline) {
			if (cancelFlag && cancelFlag->load()) {
				break;
			}
			DWORD avail = 0;
			if (!::PeekNamedPipe(hStdoutRead, nullptr, 0, nullptr, &avail, nullptr)) {
				break;
			}
			if (avail > 0) {
				char buf[4096];
				DWORD toRead = std::min<DWORD>(avail, sizeof(buf));
				DWORD bytesRead = 0;
				if (!::ReadFile(hStdoutRead, buf, toRead, &bytesRead, nullptr) || bytesRead == 0) {
					break;
				}
				lineBuf.Append(buf, static_cast<int>(bytesRead));
				const int nl = lineBuf.Find('\n');
				if (nl >= 0) {
					lineBuf = lineBuf.Left(nl);
					lineBuf.Trim();
					gotLine = true;
					break;
				}
				if (lineBuf.GetLength() > 65536) {
					break;
				}
			} else {
				DWORD exitCode = STILL_ACTIVE;
				if (::GetExitCodeProcess(pi.hProcess, &exitCode) && exitCode != STILL_ACTIVE) {
					break;
				}
				::Sleep(20);
			}
		}

		if (!gotLine) {
			CloseProcessHandles(pi.hProcess, hStdinWrite, hStdoutRead, true);
			outError = (cancelFlag && cancelFlag->load())
				? L"Cancelled."
				: L"Timed out waiting for stream-core response.";
			StreamLogger::LogAction(L"client", outError);
			return false;
		}

		rapidjson::Document doc;
		doc.Parse(lineBuf.GetString());
		if (doc.HasParseError() || !doc.IsObject()) {
			CloseProcessHandles(pi.hProcess, hStdinWrite, hStdoutRead, true);
			outError = L"Invalid JSON response from stream-core.";
			StreamLogger::LogAction(L"client", outError);
			return false;
		}

		bool ok = false;
		getJsonValue(doc, "ok", ok);
		if (!ok) {
			CStringW errStr;
			if (!getJsonValue(doc, "error", errStr) || errStr.IsEmpty()) {
				errStr = L"stream-core rejected or failed to probe the URL.";
			}
			CloseProcessHandles(pi.hProcess, hStdinWrite, hStdoutRead, false);
			outError = errStr;
			CStringW errLog;
			errLog.Format(L"stream-core error: %s", errStr.GetString());
			StreamLogger::LogAction(L"client", errLog);
			return false;
		}

		if (const auto* metaObj = GetJsonObject(doc, "metadata")) {
			parseMetaFn(metaObj, outResult.meta);
		}

		if (probeOnly) {
			CloseProcessHandles(pi.hProcess, hStdinWrite, hStdoutRead, false);
			return true;
		}

		if (!getJsonValue(doc, "bridge_url", outResult.bridgeUrl)
			|| !getJsonValue(doc, "control_url", outResult.controlUrl)
			|| !getJsonValue(doc, "control_token", outResult.controlToken)) {
			CloseProcessHandles(pi.hProcess, hStdinWrite, hStdoutRead, true);
			outError = L"Incomplete launch response from stream-core.";
			StreamLogger::LogAction(L"client", outError);
			return false;
		}

		outResult.hProcess = pi.hProcess;
		outResult.hStdinWrite = hStdinWrite;
		outResult.hStdoutRead = hStdoutRead;
		return true;
	}
}

CStreamClient::~CStreamClient()
{
	StopSession();
}

CStringW CStreamClient::FindStreamCoreExe()
{
	const CStringW progDir = GetProgramDir();
	const CStringW besideExe = progDir + L"stream-core.exe";
	if (::PathFileExistsW(besideExe)) {
		return besideExe;
	}

	const CStringW devRelease = progDir + L"..\\..\\..\\stream-core\\target\\release\\stream-core.exe";
	if (::PathFileExistsW(devRelease)) {
		return devRelease;
	}

	const CStringW devDebug = progDir + L"..\\..\\..\\stream-core\\target\\debug\\stream-core.exe";
	if (::PathFileExistsW(devDebug)) {
		return devDebug;
	}

	return besideExe;
}

CStringW CStreamClient::ExtractDisplayFilename(const CStringW& rawUrl, const StreamMetadataInfo* meta)
{
	if (meta) {
		CStringW resolved = meta->displayFilename;
		resolved.Trim();
		if (!resolved.IsEmpty()) {
			return resolved;
		}
		resolved = meta->movieTitle;
		resolved.Trim();
		if (!resolved.IsEmpty()) {
			return resolved;
		}
	}
	CUrlParser parser;
	if (parser.Parse(rawUrl) && parser.IsValid()) {
		CStringW path = parser.GetUrlPath();
		const int slash = path.ReverseFind(L'/');
		if (slash >= 0 && slash + 1 < path.GetLength()) {
			CStringW leaf = path.Mid(slash + 1);
			leaf.Trim();
			if (!leaf.IsEmpty()) {
				return leaf;
			}
		}
	}
	return L"stream.mkv";
}

bool CStreamClient::IsRunning() const
{
	return m_active.load();
}

bool CStreamClient::IsBridgeUrl(const CStringW& url) const
{
	std::lock_guard<std::mutex> lock(m_mutex);
	if (!m_active.load() || m_bridgePrefix.IsEmpty()) {
		return false;
	}
	return url.Find(m_bridgePrefix) == 0;
}

CStringW CStreamClient::GetBridgeUrl() const
{
	std::lock_guard<std::mutex> lock(m_mutex);
	return m_bridgeUrl;
}

bool CStreamClient::ParseMetadataObject(const void* jsonDocVal, StreamMetadataInfo& outMeta)
{
	const auto* val = static_cast<const rapidjson::Value*>(jsonDocVal);
	if (!val || !val->IsObject()) {
		return false;
	}

	outMeta = StreamMetadataInfo{};
	outMeta.valid = true;
	getJsonValue(*val, "final_url_redacted", outMeta.finalUrlRedacted);
	getJsonValue(*val, "content_type", outMeta.contentType);
	getJsonValue(*val, "accept_ranges_bytes", outMeta.acceptRangesBytes);
	getJsonValue(*val, "range_verified", outMeta.rangeVerified);
	getJsonValue(*val, "is_seekable", outMeta.isSeekable);
	getJsonValue(*val, "container_format", outMeta.containerFormat);
	getJsonValue(*val, "video_codec", outMeta.videoCodec);
	getJsonValue(*val, "audio_codec", outMeta.audioCodec);
	getJsonValue(*val, "movie_title", outMeta.movieTitle);
	getJsonValue(*val, "display_filename", outMeta.displayFilename);

	const auto itAudioArr = val->FindMember("audio_tracks");
	if (itAudioArr != val->MemberEnd() && itAudioArr->value.IsArray()) {
		for (const auto& item : itAudioArr->value.GetArray()) {
			if (item.IsString()) {
				CStringW s = UTF8ToWStr(item.GetString());
				if (!s.IsEmpty()) {
					outMeta.audioTracks.push_back(s);
				}
			}
		}
	}

	const auto itSubArr = val->FindMember("subtitle_tracks");
	if (itSubArr != val->MemberEnd() && itSubArr->value.IsArray()) {
		for (const auto& item : itSubArr->value.GetArray()) {
			if (item.IsString()) {
				CStringW s = UTF8ToWStr(item.GetString());
				if (!s.IsEmpty()) {
					outMeta.subtitleTracks.push_back(s);
				}
			}
		}
	}

	const auto itLen = val->FindMember("content_length");
	if (itLen != val->MemberEnd() && itLen->value.IsUint64()) {
		outMeta.hasContentLength = true;
		outMeta.contentLength = itLen->value.GetUint64();
	}

	const auto itDur = val->FindMember("duration_seconds");
	if (itDur != val->MemberEnd() && itDur->value.IsNumber()) {
		const double dur = itDur->value.GetDouble();
		if (dur > 0.0) {
			outMeta.hasDuration = true;
			outMeta.durationSeconds = dur;
		}
	}

	const auto itW = val->FindMember("video_width");
	if (itW != val->MemberEnd() && itW->value.IsUint()) {
		outMeta.videoWidth = itW->value.GetUint();
	}

	const auto itH = val->FindMember("video_height");
	if (itH != val->MemberEnd() && itH->value.IsUint()) {
		outMeta.videoHeight = itH->value.GetUint();
	}

	return true;
}

namespace
{
	bool ParseScannedItemObject(const rapidjson::Value& obj, ScannedStreamItem& out)
	{
		if (!obj.IsObject()) {
			return false;
		}
		out = ScannedStreamItem{};
		getJsonValue(obj, "url", out.url);
		getJsonValue(obj, "redacted_url", out.redactedUrl);
		getJsonValue(obj, "title", out.title);
		getJsonValue(obj, "source", out.source);
		getJsonValue(obj, "content_type", out.contentType);
		getJsonValue(obj, "seekable", out.seekable);
		getJsonValue(obj, "resolved_url", out.resolvedUrl);
		getJsonValue(obj, "error", out.error);

		auto itLen = obj.FindMember("content_length");
		if (itLen != obj.MemberEnd() && itLen->value.IsUint64()) {
			out.hasContentLength = true;
			out.contentLength = itLen->value.GetUint64();
		}
		auto itDur = obj.FindMember("duration_seconds");
		if (itDur != obj.MemberEnd() && itDur->value.IsNumber()) {
			out.hasDuration = true;
			out.durationSeconds = itDur->value.GetDouble();
		}
		auto itW = obj.FindMember("video_width");
		if (itW != obj.MemberEnd() && itW->value.IsUint()) {
			out.videoWidth = itW->value.GetUint();
		}
		auto itH = obj.FindMember("video_height");
		if (itH != obj.MemberEnd() && itH->value.IsUint()) {
			out.videoHeight = itH->value.GetUint();
		}
		auto itChk = obj.FindMember("checked_at_ms");
		if (itChk != obj.MemberEnd() && itChk->value.IsUint64()) {
			out.checkedAtMs = itChk->value.GetUint64();
		}
		auto itExp = obj.FindMember("expired_at_ms");
		if (itExp != obj.MemberEnd() && itExp->value.IsUint64()) {
			out.hasExpiredAt = true;
			out.expiredAtMs = itExp->value.GetUint64();
		}
		return !out.url.IsEmpty();
	}
}

int CStreamClient::CountLikelyHttpUrls(const CStringW& text)
{
	int count = 0;
	int pos = 0;
	const int len = text.GetLength();
	while (pos < len) {
		const int p1 = text.Find(L"https://", pos);
		const int p2 = text.Find(L"http://", pos);
		int next = -1;
		if (p1 >= 0 && p2 >= 0) {
			next = std::min(p1, p2);
		} else if (p1 >= 0) {
			next = p1;
		} else {
			next = p2;
		}
		if (next < 0) {
			break;
		}
		++count;
		pos = next + 7;
		if (count >= 100) {
			break;
		}
	}
	return count;
}

bool CStreamClient::ScanLinks(
	const CStringW& text,
	const CStringW& filePath,
	const std::vector<ScanLinkInput>& prevEntries,
	bool ytDlpEnabled,
	const CStringW& ytDlpPath,
	ScanLinksReport& outReport,
	CStringW& outError,
	const std::atomic<bool>* cancelFlag)
{
	outReport = ScanLinksReport{};
	const CStringW exePath = CStreamClient::FindStreamCoreExe();
	if (!::PathFileExistsW(exePath)) {
		outError.Format(L"stream-core.exe not found at %s", exePath.GetString());
		return false;
	}

	rapidjson::StringBuffer sb;
	rapidjson::Writer<rapidjson::StringBuffer> w(sb);
	w.StartObject();
	w.Key("mode");
	w.String("scan_links");
	w.Key("yt_dlp_enabled");
	w.Bool(ytDlpEnabled);
	if (!ytDlpPath.IsEmpty()) {
		const CStringA ydUtf8 = WStrToUTF8(ytDlpPath);
		w.Key("yt_dlp_path");
		w.String(ydUtf8.GetString(), ydUtf8.GetLength());
	}
	if (!filePath.IsEmpty()) {
		const CStringA fpUtf8 = WStrToUTF8(filePath);
		w.Key("file_path");
		w.String(fpUtf8.GetString(), fpUtf8.GetLength());
	} else if (!text.IsEmpty()) {
		const CStringA txtUtf8 = WStrToUTF8(text);
		w.Key("text");
		w.String(txtUtf8.GetString(), txtUtf8.GetLength());
	}
	if (!prevEntries.empty()) {
		w.Key("prev_entries");
		w.StartArray();
		for (const auto& pe : prevEntries) {
			w.StartObject();
			const CStringA u8 = WStrToUTF8(pe.url);
			w.Key("url");
			w.String(u8.GetString(), u8.GetLength());
			w.Key("was_playable");
			w.Bool(pe.wasPlayable);
			if (pe.hasExpiredAt) {
				w.Key("expired_at_ms");
				w.Uint64(pe.expiredAtMs);
			}
			w.EndObject();
		}
		w.EndArray();
	}
	w.EndObject();

	CStringA payload(sb.GetString(), static_cast<int>(sb.GetSize()));
	payload.Append("\n");

	SECURITY_ATTRIBUTES sa = {};
	sa.nLength = sizeof(sa);
	sa.bInheritHandle = TRUE;

	HANDLE hStdinRead = nullptr;
	HANDLE hStdinWrite = nullptr;
	HANDLE hStdoutRead = nullptr;
	HANDLE hStdoutWrite = nullptr;

	if (!::CreatePipe(&hStdinRead, &hStdinWrite, &sa, 0)) {
		outError = L"Failed to create stdin pipe for link scan.";
		return false;
	}
	::SetHandleInformation(hStdinWrite, HANDLE_FLAG_INHERIT, 0);
	if (!::CreatePipe(&hStdoutRead, &hStdoutWrite, &sa, 0)) {
		::CloseHandle(hStdinRead);
		::CloseHandle(hStdinWrite);
		outError = L"Failed to create stdout pipe for link scan.";
		return false;
	}
	::SetHandleInformation(hStdoutRead, HANDLE_FLAG_INHERIT, 0);

	STARTUPINFOW si = {};
	si.cb = sizeof(si);
	si.dwFlags = STARTF_USESTDHANDLES | STARTF_USESHOWWINDOW;
	si.wShowWindow = SW_HIDE;
	si.hStdInput = hStdinRead;
	si.hStdOutput = hStdoutWrite;
	si.hStdError = hStdoutWrite;

	PROCESS_INFORMATION pi = {};
	CStringW cmdLine;
	cmdLine.Format(L"\"%s\"", exePath.GetString());
	const BOOL created = ::CreateProcessW(
		exePath,
		cmdLine.GetBuffer(),
		nullptr,
		nullptr,
		TRUE,
		CREATE_NO_WINDOW,
		nullptr,
		GetProgramDir(),
		&si,
		&pi);
	cmdLine.ReleaseBuffer();

	::CloseHandle(hStdinRead);
	::CloseHandle(hStdoutWrite);

	if (!created) {
		::CloseHandle(hStdinWrite);
		::CloseHandle(hStdoutRead);
		outError.Format(L"Failed to start stream-core.exe (error %lu).", ::GetLastError());
		return false;
	}
	::CloseHandle(pi.hThread);

	DWORD written = 0;
	if (!::WriteFile(hStdinWrite, payload.GetString(), static_cast<DWORD>(payload.GetLength()), &written, nullptr)) {
		CloseProcessHandles(pi.hProcess, hStdinWrite, hStdoutRead, true);
		outError = L"Failed to write scan request to stream-core.";
		return false;
	}
	::CloseHandle(hStdinWrite);
	hStdinWrite = nullptr;

	CStringA lineBuf;
	const ULONGLONG deadline = ::GetTickCount64() + 120000ULL;
	bool gotLine = false;
	while (::GetTickCount64() < deadline) {
		if (cancelFlag && cancelFlag->load()) {
			break;
		}
		DWORD avail = 0;
		if (!::PeekNamedPipe(hStdoutRead, nullptr, 0, nullptr, &avail, nullptr)) {
			break;
		}
		if (avail > 0) {
			char buf[8192];
			DWORD toRead = std::min<DWORD>(avail, sizeof(buf));
			DWORD bytesRead = 0;
			if (!::ReadFile(hStdoutRead, buf, toRead, &bytesRead, nullptr) || bytesRead == 0) {
				break;
			}
			lineBuf.Append(buf, static_cast<int>(bytesRead));
			const int nl = lineBuf.Find('\n');
			if (nl >= 0) {
				lineBuf = lineBuf.Left(nl);
				lineBuf.Trim();
				gotLine = true;
				break;
			}
			if (lineBuf.GetLength() > 2 * 1024 * 1024) {
				break;
			}
		} else {
			DWORD exitCode = STILL_ACTIVE;
			if (::GetExitCodeProcess(pi.hProcess, &exitCode) && exitCode != STILL_ACTIVE) {
				break;
			}
			::Sleep(20);
		}
	}

	CloseProcessHandles(pi.hProcess, hStdinWrite, hStdoutRead, !gotLine);
	if (!gotLine) {
		outError = (cancelFlag && cancelFlag->load()) ? L"Scan cancelled." : L"Link scan timed out or returned no response.";
		return false;
	}

	rapidjson::Document doc;
	doc.Parse(lineBuf.GetString());
	if (doc.HasParseError() || !doc.IsObject()) {
		outError = L"Invalid JSON returned by stream-core scanner.";
		return false;
	}
	bool ok = false;
	getJsonValue(doc, "ok", ok);
	if (!ok) {
		if (!getJsonValue(doc, "error", outError) || outError.IsEmpty()) {
			outError = L"Link scan failed.";
		}
		return false;
	}

	const auto* repObj = GetJsonObject(doc, "report");
	if (!repObj) {
		outError = L"Missing report object in scan response.";
		return false;
	}
	auto readInt = [repObj](const char* key, int& target) {
		const auto it = repObj->FindMember(key);
		if (it != repObj->MemberEnd() && it->value.IsUint()) {
			target = static_cast<int>(it->value.GetUint());
		}
	};
	readInt("total_found", outReport.totalFound);
	readInt("truncated_count", outReport.truncatedCount);
	readInt("max_links", outReport.maxLinks);
	getJsonValue(*repObj, "yt_dlp_available", outReport.ytDlpAvailable);
	getJsonValue(*repObj, "yt_dlp_path", outReport.ytDlpPath);

	if (const auto itP = repObj->FindMember("playable"); itP != repObj->MemberEnd() && itP->value.IsArray()) {
		for (const auto& v : itP->value.GetArray()) {
			ScannedStreamItem item;
			if (ParseScannedItemObject(v, item)) {
				outReport.playable.push_back(std::move(item));
			}
		}
	}
	if (const auto itN = repObj->FindMember("not_playable"); itN != repObj->MemberEnd() && itN->value.IsArray()) {
		for (const auto& v : itN->value.GetArray()) {
			ScannedStreamItem item;
			if (ParseScannedItemObject(v, item)) {
				outReport.notPlayable.push_back(std::move(item));
			}
		}
	}

	return true;
}

bool CStreamClient::ProbeUrl(
	const CStringW& url,
	const CStringW& authHeader,
	const CStringW& extraHeaders,
	StreamMetadataInfo& outMeta,
	CStringW& outError,
	const std::atomic<bool>* cancelFlag,
	bool ytDlpEnabled,
	const CStringW& ytDlpPath)
{
	HandshakeHandles hs;
	if (!RunStreamCoreHandshake(url, authHeader, extraHeaders, true, 0, ytDlpEnabled, ytDlpPath, hs, outError, cancelFlag, &CStreamClient::ParseMetadataObject)) {
		return false;
	}
	outMeta = hs.meta;
	CStringW okLog;
	okLog.Format(
		L"probe_only ok size=%llu has_dur=%d dur=%.1fs format=%s seekable=%d",
		outMeta.contentLength,
		outMeta.hasDuration ? 1 : 0,
		outMeta.durationSeconds,
		outMeta.containerFormat.GetString(),
		outMeta.isSeekable ? 1 : 0);
	StreamLogger::LogAction(L"client", okLog);
	return true;
}

bool CStreamClient::StartSession(
	const CStringW& url,
	const CStringW& authHeader,
	const CStringW& extraHeaders,
	CStringW& outBridgeUrl,
	StreamMetadataInfo& outMeta,
	CStringW& outError,
	const std::atomic<bool>* cancelFlag,
	ULONGLONG maxRxBytesPerSec,
	bool ytDlpEnabled,
	const CStringW& ytDlpPath)
{
	StopSession();

	HandshakeHandles hs;
	if (!RunStreamCoreHandshake(url, authHeader, extraHeaders, false, maxRxBytesPerSec, ytDlpEnabled, ytDlpPath, hs, outError, cancelFlag, &CStreamClient::ParseMetadataObject)) {
		return false;
	}

	CUrlParser ctrlParser;
	if (!ctrlParser.Parse(hs.controlUrl) || !ctrlParser.IsValid() || ctrlParser.GetPortNumber() == 0) {
		CloseProcessHandles(hs.hProcess, hs.hStdinWrite, hs.hStdoutRead, true);
		outError = L"Invalid control endpoint returned by stream-core.";
		StreamLogger::LogAction(L"client", outError);
		return false;
	}

	CStringW prefix = hs.bridgeUrl;
	const int lastSlash = prefix.ReverseFind(L'/');
	if (lastSlash > 0) {
		prefix = prefix.Left(lastSlash + 1);
	}

	{
		std::lock_guard<std::mutex> lock(m_mutex);
		m_hProcess = hs.hProcess;
		m_hStdinWrite = hs.hStdinWrite;
		m_hStdoutRead = hs.hStdoutRead;
		m_controlPort = ctrlParser.GetPortNumber();
		m_controlToken = hs.controlToken;
		m_bridgePrefix = prefix;
		m_bridgeUrl = hs.bridgeUrl;
		m_active.store(true);
	}

	outMeta = hs.meta;
	outBridgeUrl = hs.bridgeUrl;

	CStringW startLog;
	startLog.Format(
		L"session ready bridge=%s size=%llu dur=%.1fs seekable=%d",
		StreamLogger::RedactUrl(outBridgeUrl).GetString(),
		outMeta.contentLength,
		outMeta.durationSeconds,
		outMeta.isSeekable ? 1 : 0);
	StreamLogger::LogAction(L"client", startLog);
	return true;
}

bool CStreamClient::StartArchiveSession(
	const CStringW& archivePath,
	CStringW& outBridgeUrl,
	StreamMetadataInfo& outMeta,
	CStringW& outError)
{
	StopSession();

	const CStringW exePath = FindStreamCoreExe();
	if (exePath.IsEmpty() || !::PathFileExistsW(exePath)) {
		outError = L"stream-core.exe was not found next to mpc-pe64.exe.";
		return false;
	}

	SECURITY_ATTRIBUTES sa = {};
	sa.nLength = sizeof(sa);
	sa.bInheritHandle = TRUE;

	HANDLE hStdinRead = nullptr, hStdinWrite = nullptr;
	HANDLE hStdoutRead = nullptr, hStdoutWrite = nullptr;
	if (!::CreatePipe(&hStdinRead, &hStdinWrite, &sa, 0) || !::CreatePipe(&hStdoutRead, &hStdoutWrite, &sa, 0)) {
		if (hStdinRead) ::CloseHandle(hStdinRead);
		if (hStdinWrite) ::CloseHandle(hStdinWrite);
		outError = L"Failed creating pipes for archive streaming.";
		return false;
	}
	::SetHandleInformation(hStdinWrite, HANDLE_FLAG_INHERIT, 0);
	::SetHandleInformation(hStdoutRead, HANDLE_FLAG_INHERIT, 0);

	STARTUPINFOW si = {};
	si.cb = sizeof(si);
	si.dwFlags = STARTF_USESTDHANDLES | STARTF_USESHOWWINDOW;
	si.wShowWindow = SW_HIDE;
	si.hStdInput = hStdinRead;
	si.hStdOutput = hStdoutWrite;
	si.hStdError = hStdoutWrite;

	CStringW cmdLine;
	cmdLine.Format(L"\"%s\"", exePath.GetString());
	std::vector<wchar_t> cmdBuf(cmdLine.GetLength() + 1, L'\0');
	wcscpy_s(cmdBuf.data(), cmdBuf.size(), cmdLine.GetString());

	PROCESS_INFORMATION pi = {};
	const BOOL launched = ::CreateProcessW(exePath, cmdBuf.data(), nullptr, nullptr, TRUE, CREATE_NO_WINDOW, nullptr, nullptr, &si, &pi);
	::CloseHandle(hStdinRead);
	::CloseHandle(hStdoutWrite);
	if (!launched) {
		::CloseHandle(hStdinWrite);
		::CloseHandle(hStdoutRead);
		outError = L"Failed starting stream-core.exe for archive playback.";
		return false;
	}
	::CloseHandle(pi.hThread);

	rapidjson::StringBuffer sb;
	rapidjson::Writer<rapidjson::StringBuffer> writer(sb);
	writer.StartObject();
	writer.Key("mode");
	writer.String("stream_archive");
	writer.Key("file_path");
	const CStringA pathUtf8 = WStrToUTF8(archivePath);
	writer.String(pathUtf8.GetString(), pathUtf8.GetLength());
	writer.EndObject();
	CStringA payload(sb.GetString());
	payload += "\n";

	DWORD written = 0;
	::WriteFile(hStdinWrite, payload.GetString(), static_cast<DWORD>(payload.GetLength()), &written, nullptr);

	CStringA lineBuf;
	const ULONGLONG deadline = ::GetTickCount64() + 10000ULL;
	bool gotLine = false;
	while (::GetTickCount64() < deadline) {
		DWORD avail = 0;
		if (!::PeekNamedPipe(hStdoutRead, nullptr, 0, nullptr, &avail, nullptr)) {
			break;
		}
		if (avail > 0) {
			char buf[4096];
			DWORD bytesRead = 0;
			if (!::ReadFile(hStdoutRead, buf, std::min<DWORD>(avail, sizeof(buf)), &bytesRead, nullptr) || bytesRead == 0) {
				break;
			}
			lineBuf.Append(buf, static_cast<int>(bytesRead));
			const int nl = lineBuf.Find('\n');
			if (nl >= 0) {
				lineBuf = lineBuf.Left(nl);
				lineBuf.Trim();
				gotLine = true;
				break;
			}
		} else {
			DWORD code = STILL_ACTIVE;
			if (::GetExitCodeProcess(pi.hProcess, &code) && code != STILL_ACTIVE) {
				break;
			}
			::Sleep(20);
		}
	}

	if (!gotLine) {
		CloseProcessHandles(pi.hProcess, hStdinWrite, hStdoutRead, true);
		outError = L"Timed out inspecting archive for zero-extraction playback.";
		return false;
	}

	rapidjson::Document doc;
	doc.Parse(lineBuf.GetString());
	bool ok = false;
	if (doc.HasParseError() || !doc.IsObject() || !getJsonValue(doc, "ok", ok) || !ok) {
		CStringW errStr;
		if (!doc.HasParseError() && doc.IsObject()) {
			getJsonValue(doc, "error", errStr);
		}
		CloseProcessHandles(pi.hProcess, hStdinWrite, hStdoutRead, true);
		outError = errStr.IsEmpty() ? L"No uncompressed stored media entry found in archive." : errStr;
		return false;
	}

	CStringW bridgeUrl;
	CStringW ctrlTok;
	if (!getJsonValue(doc, "bridge_url", bridgeUrl) || bridgeUrl.IsEmpty()) {
		CloseProcessHandles(pi.hProcess, hStdinWrite, hStdoutRead, true);
		outError = L"Archive bridge returned empty URL.";
		return false;
	}
	getJsonValue(doc, "control_token", ctrlTok);
	if (const auto* metaObj = GetJsonObject(doc, "metadata")) {
		ParseMetadataObject(metaObj, outMeta);
	}

	CStringW prefix = bridgeUrl;
	const int lastSlash = prefix.ReverseFind(L'/');
	if (lastSlash > 0) {
		prefix = prefix.Left(lastSlash + 1);
	}

	{
		std::lock_guard<std::mutex> lock(m_mutex);
		m_hProcess = pi.hProcess;
		m_hStdinWrite = hStdinWrite;
		m_hStdoutRead = hStdoutRead;
		m_controlPort = 0;
		m_controlToken = ctrlTok;
		m_bridgePrefix = prefix;
		m_bridgeUrl = bridgeUrl;
		m_active.store(true);
	}
	outBridgeUrl = bridgeUrl;
	return true;
}

bool CStreamClient::ControlHttpRequest(LPCWSTR verb, LPCWSTR path, CStringA& outBody) const
{
	INTERNET_PORT port = 0;
	CStringW token;
	{
		std::lock_guard<std::mutex> lock(m_mutex);
		if (!m_active.load() || m_controlPort == 0 || m_controlToken.IsEmpty()) {
			return false;
		}
		port = m_controlPort;
		token = m_controlToken;
	}

	HINTERNET hInt = ::InternetOpenW(L"MPC-PE/1.9", INTERNET_OPEN_TYPE_DIRECT, nullptr, nullptr, 0);
	if (!hInt) {
		return false;
	}

	DWORD timeoutMs = 1500;
	::InternetSetOptionW(hInt, INTERNET_OPTION_CONNECT_TIMEOUT, &timeoutMs, sizeof(timeoutMs));
	::InternetSetOptionW(hInt, INTERNET_OPTION_RECEIVE_TIMEOUT, &timeoutMs, sizeof(timeoutMs));

	HINTERNET hConn = ::InternetConnectW(hInt, L"127.0.0.1", port, nullptr, nullptr, INTERNET_SERVICE_HTTP, 0, 0);
	if (!hConn) {
		::InternetCloseHandle(hInt);
		return false;
	}

	const DWORD flags = INTERNET_FLAG_NO_CACHE_WRITE | INTERNET_FLAG_RELOAD | INTERNET_FLAG_PRAGMA_NOCACHE | INTERNET_FLAG_NO_COOKIES;
	HINTERNET hReq = ::HttpOpenRequestW(hConn, verb, path, nullptr, nullptr, nullptr, flags, 0);
	if (!hReq) {
		::InternetCloseHandle(hConn);
		::InternetCloseHandle(hInt);
		return false;
	}

	CStringW hdr;
	hdr.Format(L"X-Control-Token: %s\r\n", token.GetString());
	BOOL sent = ::HttpSendRequestW(hReq, hdr.GetString(), hdr.GetLength(), nullptr, 0);

	DWORD statusCode = 0;
	DWORD statusSize = sizeof(statusCode);
	if (sent && ::HttpQueryInfoW(hReq, HTTP_QUERY_STATUS_CODE | HTTP_QUERY_FLAG_NUMBER, &statusCode, &statusSize, nullptr) && statusCode == 200) {
		char buf[4096];
		DWORD readBytes = 0;
		while (::InternetReadFile(hReq, buf, sizeof(buf), &readBytes) && readBytes > 0) {
			outBody.Append(buf, static_cast<int>(readBytes));
			if (outBody.GetLength() > 131072) {
				break;
			}
		}
	} else {
		sent = FALSE;
	}

	::InternetCloseHandle(hReq);
	::InternetCloseHandle(hConn);
	::InternetCloseHandle(hInt);
	return sent == TRUE;
}

bool CStreamClient::PollStatus(StreamMetricsInfo& outMetrics, StreamMetadataInfo* outMeta)
{
	CStringA body;
	if (!ControlHttpRequest(L"GET", L"/control/status", body) || body.IsEmpty()) {
		return false;
	}

	rapidjson::Document doc;
	doc.Parse(body.GetString());
	if (doc.HasParseError() || !doc.IsObject()) {
		return false;
	}

	outMetrics = StreamMetricsInfo{};
	getJsonValue(doc, "active", outMetrics.active);

	if (const auto* metricsObj = GetJsonObject(doc, "metrics")) {
		auto readU64 = [metricsObj](const char* key, ULONGLONG& target) {
			const auto it = metricsObj->FindMember(key);
			if (it != metricsObj->MemberEnd() && it->value.IsUint64()) {
				target = it->value.GetUint64();
			}
		};
		auto readDouble = [metricsObj](const char* key, double& target) {
			const auto it = metricsObj->FindMember(key);
			if (it != metricsObj->MemberEnd() && it->value.IsNumber()) {
				target = it->value.GetDouble();
			}
		};

		readU64("rx_bytes_total", outMetrics.rxBytesTotal);
		readU64("tx_bytes_total", outMetrics.txBytesTotal);
		readDouble("rx_bytes_per_sec", outMetrics.rxBytesPerSec);
		readDouble("tx_bytes_per_sec", outMetrics.txBytesPerSec);
		readU64("buffered_bytes", outMetrics.bufferedBytes);
		readU64("buffer_capacity_bytes", outMetrics.bufferCapacityBytes);
		readU64("ahead_bytes", outMetrics.aheadBytes);
		readU64("active_connections", outMetrics.activeConnections);
		readU64("retry_count", outMetrics.retryCount);
		readU64("ping_ms", outMetrics.pingMs);
	}

	if (outMeta) {
		if (const auto* metaObj = GetJsonObject(doc, "metadata")) {
			ParseMetadataObject(metaObj, *outMeta);
		}
	}

	return true;
}

bool CStreamClient::SetBandwidthLimit(ULONGLONG bytesPerSec)
{
	CStringW path;
	path.Format(L"/control/throttle?bps=%llu", bytesPerSec);
	CStringA body;
	const bool ok = ControlHttpRequest(L"POST", path.GetString(), body);
	CStringW msg;
	msg.Format(L"SetBandwidthLimit bps=%llu ok=%d", bytesPerSec, ok ? 1 : 0);
	StreamLogger::LogAction(L"client", msg);
	return ok;
}

bool CStreamClient::SetQualityMode(const CStringW& mode)
{
	CStringW path;
	path.Format(L"/control/quality?mode=%s", mode.GetString());
	CStringA body;
	const bool ok = ControlHttpRequest(L"POST", path.GetString(), body);
	CStringW msg;
	msg.Format(L"SetQualityMode mode=%s ok=%d", mode.GetString(), ok ? 1 : 0);
	StreamLogger::LogAction(L"client", msg);
	return ok;
}

void CStreamClient::StopSession()
{
	const bool wasActive = m_active.load();
	if (wasActive) {
		StreamLogger::LogAction(L"client", L"stopping stream session via /control/stop");
		CStringA body;
		ControlHttpRequest(L"POST", L"/control/stop", body);
	}

	m_active.store(false);

	HANDLE hProc = nullptr;
	HANDLE hIn = nullptr;
	HANDLE hOut = nullptr;
	{
		std::lock_guard<std::mutex> lock(m_mutex);
		hProc = m_hProcess;
		hIn = m_hStdinWrite;
		hOut = m_hStdoutRead;
		m_hProcess = nullptr;
		m_hStdinWrite = nullptr;
		m_hStdoutRead = nullptr;
		m_controlPort = 0;
		m_controlToken.Empty();
		m_bridgePrefix.Empty();
		m_bridgeUrl.Empty();
	}

	if (hIn) {
		::CloseHandle(hIn);
	}
	if (hOut) {
		::CloseHandle(hOut);
	}
	if (hProc) {
		if (::WaitForSingleObject(hProc, 1500) == WAIT_TIMEOUT) {
			::TerminateProcess(hProc, 0);
			StreamLogger::LogAction(L"client", L"terminated stream-core process after wait timeout");
		}
		::CloseHandle(hProc);
	}
}
