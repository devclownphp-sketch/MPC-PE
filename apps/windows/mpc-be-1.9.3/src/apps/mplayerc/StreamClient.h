#pragma once

#include <atomic>
#include <mutex>
#include <vector>

struct StreamMetadataInfo {
	bool valid = false;
	CStringW finalUrlRedacted;
	bool hasContentLength = false;
	ULONGLONG contentLength = 0;
	CStringW contentType;
	bool acceptRangesBytes = false;
	bool rangeVerified = false;
	bool isSeekable = false;
	CStringW containerFormat;
	bool hasDuration = false;
	double durationSeconds = 0.0;
	CStringW videoCodec;
	CStringW audioCodec;
	UINT32 videoWidth = 0;
	UINT32 videoHeight = 0;
	CStringW movieTitle;
	CStringW displayFilename;
	std::vector<CStringW> audioTracks;
	std::vector<CStringW> subtitleTracks;
};

struct StreamMetricsInfo {
	bool active = false;
	ULONGLONG rxBytesTotal = 0;
	ULONGLONG txBytesTotal = 0;
	double rxBytesPerSec = 0.0;
	double txBytesPerSec = 0.0;
	ULONGLONG bufferedBytes = 0;
	ULONGLONG bufferCapacityBytes = 0;
	ULONGLONG aheadBytes = 0;
	ULONGLONG activeConnections = 0;
	ULONGLONG retryCount = 0;
	ULONGLONG pingMs = 0;
};

struct ScannedStreamItem {
	CStringW url;
	CStringW redactedUrl;
	CStringW title;
	CStringW source;
	CStringW contentType;
	bool hasContentLength = false;
	ULONGLONG contentLength = 0;
	bool hasDuration = false;
	double durationSeconds = 0.0;
	UINT32 videoWidth = 0;
	UINT32 videoHeight = 0;
	bool seekable = false;
	CStringW resolvedUrl;
	CStringW error;
	ULONGLONG checkedAtMs = 0;
	bool hasExpiredAt = false;
	ULONGLONG expiredAtMs = 0;
};

struct ScanLinkInput {
	CStringW url;
	bool wasPlayable = false;
	bool hasExpiredAt = false;
	ULONGLONG expiredAtMs = 0;
};

struct ScanLinksReport {
	int totalFound = 0;
	int truncatedCount = 0;
	int maxLinks = 50;
	bool ytDlpAvailable = false;
	CStringW ytDlpPath;
	std::vector<ScannedStreamItem> playable;
	std::vector<ScannedStreamItem> notPlayable;
};

class CStreamClient
{
public:
	CStreamClient() = default;
	~CStreamClient();

	CStreamClient(const CStreamClient&) = delete;
	CStreamClient& operator=(const CStreamClient&) = delete;

	static bool ProbeUrl(
		const CStringW& url,
		const CStringW& authHeader,
		const CStringW& extraHeaders,
		StreamMetadataInfo& outMeta,
		CStringW& outError,
		const std::atomic<bool>* cancelFlag = nullptr,
		bool ytDlpEnabled = false,
		const CStringW& ytDlpPath = L"");

	static bool ScanLinks(
		const CStringW& text,
		const CStringW& filePath,
		const std::vector<ScanLinkInput>& prevEntries,
		bool ytDlpEnabled,
		const CStringW& ytDlpPath,
		ScanLinksReport& outReport,
		CStringW& outError,
		const std::atomic<bool>* cancelFlag = nullptr);

	static int CountLikelyHttpUrls(const CStringW& text);

	bool StartSession(
		const CStringW& url,
		const CStringW& authHeader,
		const CStringW& extraHeaders,
		CStringW& outBridgeUrl,
		StreamMetadataInfo& outMeta,
		CStringW& outError,
		const std::atomic<bool>* cancelFlag = nullptr,
		ULONGLONG maxRxBytesPerSec = 0,
		bool ytDlpEnabled = false,
		const CStringW& ytDlpPath = L"");

	bool StartArchiveSession(
		const CStringW& archivePath,
		CStringW& outBridgeUrl,
		StreamMetadataInfo& outMeta,
		CStringW& outError);

	bool PollStatus(StreamMetricsInfo& outMetrics, StreamMetadataInfo* outMeta = nullptr);
	bool SetBandwidthLimit(ULONGLONG bytesPerSec);
	bool SetQualityMode(const CStringW& mode);
	void StopSession();
	bool IsRunning() const;
	bool IsBridgeUrl(const CStringW& url) const;
	CStringW GetBridgeUrl() const;

	static CStringW FindStreamCoreExe();
	static CStringW ExtractDisplayFilename(const CStringW& rawUrl, const StreamMetadataInfo* meta = nullptr);

private:
	mutable std::mutex m_mutex;
	HANDLE m_hProcess = nullptr;
	HANDLE m_hStdinWrite = nullptr;
	HANDLE m_hStdoutRead = nullptr;
	WORD m_controlPort = 0;
	CStringW m_controlToken;
	CStringW m_bridgePrefix;
	CStringW m_bridgeUrl;
	std::atomic<bool> m_active{ false };

	bool ControlHttpRequest(LPCWSTR verb, LPCWSTR path, CStringA& outBody) const;
	static bool ParseMetadataObject(const void* jsonDocVal, StreamMetadataInfo& outMeta);
};
