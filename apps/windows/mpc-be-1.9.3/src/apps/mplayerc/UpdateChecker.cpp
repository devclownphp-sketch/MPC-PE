/*
 * (C) 2013-2026 see Authors.txt
 *
 * This file is part of MPC-BE.
 *
 * MPC-BE is free software; you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation; either version 3 of the License, or
 * (at your option) any later version.
 *
 * MPC-BE is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with this program.  If not, see <http://www.gnu.org/licenses/>.
 *
 */

#include "stdafx.h"
#include "DSUtil/FileHandle.h"
#include "DSUtil/text.h"
#include "rapidjsonHelper.h"
#include "ExtLib/rapidjson/include/rapidjson/stringbuffer.h"
#include "ExtLib/rapidjson/include/rapidjson/writer.h"
#include "StreamClient.h"
#include "StreamLogger.h"
#include "UpdateChecker.h"
#include "controls/DarkTheme.h"
#include "resource.h"

#include "Version.h"

namespace
{
	constexpr LPCWSTR kStreamCoreCurrentVersion = L"1.9.3.1.2";
	constexpr LPCSTR kStreamCoreCurrentVersionA = "1.9.3.1.2";

	void CloseUpdaterHandles(HANDLE& hProcess, HANDLE& hStdinWrite, HANDLE& hStdoutRead, bool terminate)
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
				::WaitForSingleObject(hProcess, 1500);
			}
			::CloseHandle(hProcess);
			hProcess = nullptr;
		}
	}

	bool RunStreamCoreUpdaterJson(const CStringA& payload, DWORD timeoutMs, CStringA& outLine, CStringW& outError)
	{
		outLine.Empty();
		const CStringW exePath = CStreamClient::FindStreamCoreExe();
		if (!::PathFileExistsW(exePath)) {
			outError.Format(L"stream-core.exe not found at %s", exePath.GetString());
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
			outError = L"Failed to create stdin pipe for updater.";
			return false;
		}
		::SetHandleInformation(hStdinWrite, HANDLE_FLAG_INHERIT, 0);

		if (!::CreatePipe(&hStdoutRead, &hStdoutWrite, &sa, 0)) {
			::CloseHandle(hStdinRead);
			::CloseHandle(hStdinWrite);
			outError = L"Failed to create stdout pipe for updater.";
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
			CloseUpdaterHandles(pi.hProcess, hStdinWrite, hStdoutRead, true);
			outError = L"Failed to write update request to stream-core.";
			return false;
		}
		::CloseHandle(hStdinWrite);
		hStdinWrite = nullptr;

		const ULONGLONG deadline = ::GetTickCount64() + timeoutMs;
		bool gotLine = false;
		while (::GetTickCount64() < deadline) {
			DWORD avail = 0;
			if (!::PeekNamedPipe(hStdoutRead, nullptr, 0, nullptr, &avail, nullptr)) {
				break;
			}
			if (avail > 0) {
				char buf[8192];
				const DWORD toRead = std::min<DWORD>(avail, sizeof(buf));
				DWORD bytesRead = 0;
				if (!::ReadFile(hStdoutRead, buf, toRead, &bytesRead, nullptr) || bytesRead == 0) {
					break;
				}
				outLine.Append(buf, static_cast<int>(bytesRead));
				const int nl = outLine.Find('\n');
				if (nl >= 0) {
					outLine = outLine.Left(nl);
					outLine.Trim();
					gotLine = true;
					break;
				}
				if (outLine.GetLength() > 1024 * 1024) {
					break;
				}
			} else {
				DWORD exitCode = STILL_ACTIVE;
				if (::GetExitCodeProcess(pi.hProcess, &exitCode) && exitCode != STILL_ACTIVE) {
					break;
				}
				::Sleep(25);
			}
		}

		CloseUpdaterHandles(pi.hProcess, hStdinWrite, hStdoutRead, !gotLine);
		if (!gotLine) {
			outError = L"Update check timed out or returned no response.";
			return false;
		}
		return true;
	}

	CStringW GetInstallDirNoSlash()
	{
		CStringW dir = GetProgramDir();
		dir.TrimRight(L"\\/");
		return dir;
	}

	bool DownloadAndLaunchInstaller(
		const CStringW& assetUrl,
		ULONGLONG expectedSize,
		const CStringW& expectedSha256,
		CStringW& outError)
	{
		wchar_t tempDir[MAX_PATH] = {};
		const DWORD n = ::GetTempPathW(MAX_PATH, tempDir);
		if (n == 0 || n >= MAX_PATH) {
			outError = L"Could not locate Windows temp folder.";
			return false;
		}
		CStringW destPath(tempDir);
		if (destPath.Right(1) != L"\\") {
			destPath.AppendChar(L'\\');
		}
		destPath.Append(L"MPC-PE-Update.exe");

		rapidjson::StringBuffer sb;
		rapidjson::Writer<rapidjson::StringBuffer> w(sb);
		w.StartObject();
		w.Key("mode");
		w.String("download_update");
		w.Key("asset_url");
		const CStringA urlUtf8 = WStrToUTF8(assetUrl);
		w.String(urlUtf8.GetString(), urlUtf8.GetLength());
		w.Key("dest_path");
		const CStringA destUtf8 = WStrToUTF8(destPath);
		w.String(destUtf8.GetString(), destUtf8.GetLength());
		if (expectedSize > 0) {
			w.Key("expected_size");
			w.Uint64(expectedSize);
		}
		if (!expectedSha256.IsEmpty()) {
			w.Key("expected_sha256");
			const CStringA shaUtf8 = WStrToUTF8(expectedSha256);
			w.String(shaUtf8.GetString(), shaUtf8.GetLength());
		}
		w.EndObject();

		CStringA payload(sb.GetString(), static_cast<int>(sb.GetSize()));
		payload.Append("\n");

		CStringA respLine;
		if (!RunStreamCoreUpdaterJson(payload, 300000, respLine, outError)) {
			return false;
		}

		rapidjson::Document doc;
		doc.Parse(respLine.GetString());
		if (doc.HasParseError() || !doc.IsObject()) {
			outError = L"Invalid response returned while downloading update.";
			return false;
		}
		bool ok = false;
		getJsonValue(doc, "ok", ok);
		if (!ok) {
			CStringW errStr;
			getJsonValue(doc, "error", errStr);
			outError = errStr.IsEmpty() ? L"Update download failed verification." : errStr;
			return false;
		}

		const auto* dlObj = GetJsonObject(doc, "update_download");
		CStringW savedPath = destPath;
		if (dlObj) {
			CStringW parsedSaved;
			if (getJsonValue(*dlObj, "saved_path", parsedSaved) && !parsedSaved.IsEmpty()) {
				savedPath = parsedSaved;
			}
		}
		if (!::PathFileExistsW(savedPath)) {
			outError = L"Downloaded installer file is missing.";
			return false;
		}

		const CStringW installDir = GetInstallDirNoSlash();
		CStringW cmdLine;
		cmdLine.Format(
			L"\"%s\" --silent --wait-pid %lu --dir \"%s\" --relaunch",
			savedPath.GetString(),
			::GetCurrentProcessId(),
			installDir.GetString());

		STARTUPINFOW si = {};
		si.cb = sizeof(si);
		PROCESS_INFORMATION pi = {};
		const BOOL spawned = ::CreateProcessW(
			savedPath,
			cmdLine.GetBuffer(),
			nullptr,
			nullptr,
			FALSE,
			0,
			nullptr,
			tempDir,
			&si,
			&pi);
		cmdLine.ReleaseBuffer();

		if (!spawned) {
			outError.Format(L"Failed to launch installer (error %lu).", ::GetLastError());
			return false;
		}
		::CloseHandle(pi.hThread);
		::CloseHandle(pi.hProcess);
		return true;
	}
}

bool UpdateChecker::IsTimeToAutoUpdate(int delay, time_t lastcheck)
{
	return (time(nullptr) >= lastcheck + delay * 24 * 3600);
}

void UpdateChecker::CheckForUpdate(bool autocheck)
{
	CAutoLock lock(&csUpdating);

	if (!bUpdating) {
		bUpdating = true;
		AfxBeginThread(RunCheckForUpdateThread, (LPVOID)autocheck);
	}
}

Update_Status UpdateChecker::CheckNewVersion()
{
	m_UpdateURL.Empty();
	m_UpdateVersionStr.Empty();
	m_UpdateAssetUrl.Empty();
	m_UpdateExpectedSha256.Empty();
	m_UpdateExpectedSize = 0;
	m_UpdateSignedVerified = false;
	m_UpdateNotes.Empty();
	m_LastErrorMsg.Empty();
	m_UpdateVersion = {};

	rapidjson::StringBuffer sb;
	rapidjson::Writer<rapidjson::StringBuffer> w(sb);
	w.StartObject();
	w.Key("mode");
	w.String("check_update");
	w.Key("current_version");
	w.String(kStreamCoreCurrentVersionA);
	w.EndObject();

	CStringA payload(sb.GetString(), static_cast<int>(sb.GetSize()));
	payload.Append("\n");

	CStringA respLine;
	CStringW err;
	if (!RunStreamCoreUpdaterJson(payload, 60000, respLine, err)) {
		m_LastErrorMsg = err;
		StreamLogger::LogAction(L"updater", err);
		return UPDATER_ERROR_CONNECT;
	}

	rapidjson::Document json;
	if (json.Parse(respLine.GetString()).HasParseError() || !json.IsObject()) {
		m_LastErrorMsg = L"Invalid update response from stream-core.";
		StreamLogger::LogAction(L"updater", m_LastErrorMsg);
		return UPDATER_ERROR_DATA;
	}

	bool ok = false;
	getJsonValue(json, "ok", ok);
	if (!ok) {
		CStringW errStr;
		getJsonValue(json, "error", errStr);
		m_LastErrorMsg = errStr.IsEmpty() ? L"Unable to check for updates." : errStr;
		StreamLogger::LogAction(L"updater", m_LastErrorMsg);
		const CStringW lower = CStringW(m_LastErrorMsg).MakeLower();
		if (lower.Find(L"no internet") >= 0 || lower.Find(L"unreachable") >= 0 || lower.Find(L"timed out") >= 0) {
			return UPDATER_ERROR_CONNECT;
		}
		return UPDATER_ERROR_DATA;
	}

	const auto* checkObj = GetJsonObject(json, "update_check");
	if (!checkObj) {
		m_LastErrorMsg = L"Missing update check details in response.";
		return UPDATER_ERROR_DATA;
	}

	bool available = false;
	getJsonValue(*checkObj, "update_available", available);
	getJsonValue(*checkObj, "signed_verified", m_UpdateSignedVerified);
	getJsonValue(*checkObj, "latest_version", m_UpdateVersionStr);
	getJsonValue(*checkObj, "asset_url", m_UpdateAssetUrl);
	getJsonValue(*checkObj, "expected_sha256", m_UpdateExpectedSha256);
	getJsonValue(*checkObj, "notes", m_UpdateNotes);
	if (const auto it = checkObj->FindMember("expected_size"); it != checkObj->MemberEnd() && it->value.IsUint64()) {
		m_UpdateExpectedSize = it->value.GetUint64();
	}

	if (!available) {
		return UPDATER_NO_NEW_VERSION;
	}
	if (m_UpdateAssetUrl.IsEmpty()) {
		m_LastErrorMsg = L"Release does not provide MPC-PE-Portable-Setup.exe.";
		return UPDATER_ERROR_DATA;
	}

	m_UpdateURL = m_UpdateAssetUrl;
	swscanf_s(
		m_UpdateVersionStr,
		L"%u.%u.%u.%u",
		&m_UpdateVersion.major,
		&m_UpdateVersion.minor,
		&m_UpdateVersion.patch,
		&m_UpdateVersion.revision);
	return UPDATER_NEW_VERSION_IS_AVAILABLE;
}

UINT UpdateChecker::RunCheckForUpdateThread(LPVOID pParam)
{
	bool autocheck = !!pParam;
	Update_Status updateStatus = CheckNewVersion();

	if (!autocheck || updateStatus == UPDATER_NEW_VERSION_IS_AVAILABLE) {
		CStringW text;
		UINT nType = MB_OK;

		switch (updateStatus) {
		case UPDATER_ERROR_CONNECT:
			if (!m_LastErrorMsg.IsEmpty()) {
				text = m_LastErrorMsg;
			} else {
				text.LoadString(IDS_UPDATE_ERROR_CONNECT);
			}
			nType = MB_OK | MB_ICONHAND;
			break;
		case UPDATER_ERROR_DATA:
			if (!m_LastErrorMsg.IsEmpty()) {
				text = m_LastErrorMsg;
			} else {
				text.LoadString(IDS_UPDATE_ERROR_DATA);
			}
			nType = MB_OK | MB_ICONHAND;
			break;
		case UPDATER_NO_NEW_VERSION: {
			if (!m_UpdateAssetUrl.IsEmpty() && !m_UpdateVersionStr.IsEmpty()) {
				const LPCWSTR sigStatus = m_UpdateSignedVerified
					? L"Ed25519 signature verified"
					: L"HTTPS GitHub + SHA-256 checked";
				const CStringW installDir = GetInstallDirNoSlash();
				if (m_UpdateVersionStr.CompareNoCase(kStreamCoreCurrentVersion) != 0) {
					text.Format(
						L"Your installed build (%s) differs from the latest official GitHub main release (%s).\n\n"
						L"Verification: %s\n"
						L"Install folder: %s\n\n"
						L"Download and install %s directly in-place now?\n"
						L"The player will close and restart automatically after updating.",
						kStreamCoreCurrentVersion,
						m_UpdateVersionStr.GetString(),
						sigStatus,
						installDir.GetString(),
						m_UpdateVersionStr.GetString());
					nType = MB_YESNO | MB_ICONQUESTION;
				} else {
					text.Format(
						L"You are running the latest stable version of MPC-PE (Pink Edition) (%s).\n\n"
						L"Verification: %s\n"
						L"Install folder: %s\n\n"
						L"Reinstall / repair directly from the official GitHub main release now?",
						kStreamCoreCurrentVersion,
						sigStatus,
						installDir.GetString());
					nType = MB_YESNO | MB_ICONINFORMATION;
				}
			} else {
				text.Format(L"You are running the latest stable version of MPC-PE (Pink Edition) (%s).", kStreamCoreCurrentVersion);
				nType = MB_OK | MB_ICONINFORMATION;
			}
			break;
		}
		case UPDATER_NEW_VERSION_IS_AVAILABLE: {
			const LPCWSTR sigStatus = m_UpdateSignedVerified
				? L"Ed25519 signature verified"
				: L"Unpinned build (HTTPS GitHub + SHA-256 checked)";
			CStringW notesSnippet = m_UpdateNotes;
			notesSnippet.Trim();
			if (notesSnippet.GetLength() > 600) {
				notesSnippet = notesSnippet.Left(600) + L"...";
			}
			const CStringW installDir = GetInstallDirNoSlash();
			text.Format(
				L"A new stable release of MPC-PE (Pink Edition) is available.\n\n"
				L"Current version: %s\n"
				L"New version: %s\n"
				L"Verification: %s\n"
				L"Install folder: %s\n\n"
				L"%s%s"
				L"Download and install in-place now?\n"
				L"The player will close and restart automatically after updating.",
				kStreamCoreCurrentVersion,
				m_UpdateVersionStr.GetString(),
				sigStatus,
				installDir.GetString(),
				notesSnippet.IsEmpty() ? L"" : notesSnippet.GetString(),
				notesSnippet.IsEmpty() ? L"" : L"\n\n");
			nType = MB_YESNO | MB_ICONQUESTION;
			break;
		}
		default:
			ASSERT(0);
		}

		DarkTheme::CDarkMessageBoxHook mbHook;
		const bool offerDirectInstall =
			(updateStatus == UPDATER_NEW_VERSION_IS_AVAILABLE)
			|| (updateStatus == UPDATER_NO_NEW_VERSION && !m_UpdateAssetUrl.IsEmpty() && !m_UpdateVersionStr.IsEmpty());
		if (offerDirectInstall) {
			if (IDYES == AfxMessageBox(text, nType)) {
				CStringW dlErr;
				if (DownloadAndLaunchInstaller(m_UpdateAssetUrl, m_UpdateExpectedSize, m_UpdateExpectedSha256, dlErr)) {
					StreamLogger::LogAction(L"updater", L"verified update downloaded; launching installer and exiting for auto-restart");
					if (CWnd* pMain = AfxGetMainWnd(); pMain && ::IsWindow(pMain->m_hWnd)) {
						::PostMessageW(pMain->m_hWnd, WM_COMMAND, ID_FILE_EXIT, 0);
					}
				} else {
					StreamLogger::LogAction(L"updater", dlErr);
					AfxMessageBox(dlErr, MB_OK | MB_ICONHAND);
				}
			}
		} else {
			AfxMessageBox(text, nType);
		}
	}

	if (autocheck && updateStatus >= UPDATER_NO_NEW_VERSION) {
		AfxGetAppSettings().tUpdaterLastCheck = time(nullptr);
	}

	bUpdating = false;

	return 0;
}
