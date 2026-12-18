#pragma once

class StreamLogger
{
public:
	static CStringW GetLogFilePath();
	static CStringW RedactUrl(const CStringW& url);
	static void LogAction(LPCWSTR component, const CStringW& message);
	static void LogAction(LPCWSTR component, LPCWSTR message);
};
