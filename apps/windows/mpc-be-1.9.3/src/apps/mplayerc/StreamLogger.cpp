#include "stdafx.h"
#include "StreamLogger.h"
#include "DSUtil/FileHandle.h"
#include "DSUtil/UrlParser.h"
#include <mutex>

namespace
{
	constexpr ULONGLONG kMaxLogBytes = 5ULL * 1024ULL * 1024ULL;

	std::mutex& GetLogMutex()
	{
		static std::mutex s_mutex;
		return s_mutex;
	}
}

CStringW StreamLogger::GetLogFilePath()
{
	return GetProgramDir() + L"logs\\mpc-be-stream.log";
}

CStringW StreamLogger::RedactUrl(const CStringW& url)
{
	CStringW copy(url);
	copy.Trim();
	if (copy.IsEmpty()) {
		return L"<empty>";
	}

	const int frag = copy.Find(L'#');
	if (frag >= 0) {
		copy = copy.Left(frag);
	}

	const int query = copy.Find(L'?');
	if (query >= 0) {
		copy = copy.Left(query) + L"?REDACTED";
	}

	const int schemeEnd = copy.Find(L"://");
	if (schemeEnd >= 0) {
		const int authStart = schemeEnd + 3;
		const int pathStart = copy.Find(L'/', authStart);
		const int authEnd = (pathStart >= 0) ? pathStart : copy.GetLength();
		const int atPos = copy.Find(L'@', authStart);
		if (atPos >= 0 && atPos < authEnd) {
			copy = copy.Left(authStart) + L"REDACTED@" + copy.Mid(atPos + 1);
		}
	}

	const int bridgeTok = copy.Find(L"/s/");
	if (bridgeTok >= 0) {
		const int tokStart = bridgeTok + 3;
		const int nextSlash = copy.Find(L'/', tokStart);
		if (nextSlash > tokStart) {
			copy = copy.Left(tokStart) + L"<REDACTED>" + copy.Mid(nextSlash);
		} else {
			copy = copy.Left(tokStart) + L"<REDACTED>";
		}
	}

	return copy;
}

void StreamLogger::LogAction(LPCWSTR component, LPCWSTR message)
{
	LogAction(component, CStringW(message ? message : L""));
}

void StreamLogger::LogAction(LPCWSTR component, const CStringW& message)
{
	std::lock_guard<std::mutex> lock(GetLogMutex());

	const CStringW logDir = GetProgramDir() + L"logs";
	::CreateDirectoryW(logDir, nullptr);

	const CStringW logPath = logDir + L"\\mpc-be-stream.log";
	WIN32_FILE_ATTRIBUTE_DATA attr = {};
	if (::GetFileAttributesExW(logPath, GetFileExInfoStandard, &attr)) {
		const ULONGLONG fileSize = (static_cast<ULONGLONG>(attr.nFileSizeHigh) << 32) | attr.nFileSizeLow;
		if (fileSize >= kMaxLogBytes) {
			const CStringW backupPath = logDir + L"\\mpc-be-stream.prev.log";
			::DeleteFileW(backupPath);
			::MoveFileW(logPath, backupPath);
		}
	}

	HANDLE hFile = ::CreateFileW(
		logPath,
		FILE_APPEND_DATA,
		FILE_SHARE_READ | FILE_SHARE_WRITE,
		nullptr,
		OPEN_ALWAYS,
		FILE_ATTRIBUTE_NORMAL,
		nullptr);
	if (hFile == INVALID_HANDLE_VALUE) {
		return;
	}

	SYSTEMTIME st = {};
	::GetSystemTime(&st);

	CStringW clean(message);
	clean.Replace(L'\r', L' ');
	clean.Replace(L'\n', L' ');

	CStringW line;
	line.Format(
		L"[%04u-%02u-%02u %02u:%02u:%02u.%03uZ] [pid:%lu] [mpc-be:%s] %s\r\n",
		st.wYear,
		st.wMonth,
		st.wDay,
		st.wHour,
		st.wMinute,
		st.wSecond,
		st.wMilliseconds,
		::GetCurrentProcessId(),
		component ? component : L"app",
		clean.GetString());

	const CStringA utf8 = WStrToUTF8(line);
	DWORD written = 0;
	::WriteFile(hFile, utf8.GetString(), static_cast<DWORD>(utf8.GetLength()), &written, nullptr);
	::CloseHandle(hFile);
}
