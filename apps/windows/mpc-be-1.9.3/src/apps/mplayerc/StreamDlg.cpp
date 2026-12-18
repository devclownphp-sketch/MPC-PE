#include "stdafx.h"
#include "StreamDlg.h"
#include "StreamLogger.h"
#include "MainFrm.h"
#include "resource.h"
#include "controls/DarkTheme.h"
#include "DSUtil/UrlParser.h"
#include <cmath>

namespace
{
	struct HeadroomPreset {
		LPCWSTR label;
		double multiplier;
	};

	constexpr HeadroomPreset kHeadroomPresets[] = {
		{ L"+25% headroom (1.25x)", 1.25 },
		{ L"+50% headroom (1.50x)", 1.50 },
		{ L"+100% headroom (2.00x)", 2.00 },
	};

	CStringW FormatDecimalSize(ULONGLONG bytes)
	{
		CStringW out;
		if (bytes >= 1000000000ULL) {
			out.Format(L"%.2f GB (%llu MB)", static_cast<double>(bytes) / 1000000000.0, bytes / 1000000ULL);
		} else if (bytes >= 1000000ULL) {
			out.Format(L"%.2f MB", static_cast<double>(bytes) / 1000000.0);
		} else if (bytes >= 1000ULL) {
			out.Format(L"%.1f KB", static_cast<double>(bytes) / 1000.0);
		} else {
			out.Format(L"%llu B", bytes);
		}
		return out;
	}

	CStringW FormatShortSize(ULONGLONG bytes)
	{
		CStringW out;
		if (bytes >= 1000000000ULL) {
			out.Format(L"%.2f GB", static_cast<double>(bytes) / 1000000000.0);
		} else if (bytes >= 1000000ULL) {
			out.Format(L"%.2f MB", static_cast<double>(bytes) / 1000000.0);
		} else {
			out.Format(L"%llu KB", bytes / 1000ULL);
		}
		return out;
	}

	CStringW FormatDurationHms(double totalSeconds)
	{
		if (totalSeconds <= 0.0 || !std::isfinite(totalSeconds)) {
			return L"Unknown";
		}
		const ULONGLONG secs = static_cast<ULONGLONG>(totalSeconds + 0.5);
		const ULONGLONG h = secs / 3600ULL;
		const ULONGLONG m = (secs % 3600ULL) / 60ULL;
		const ULONGLONG s = secs % 60ULL;
		CStringW out;
		if (h > 0) {
			out.Format(L"%lluh %02llum %02llus (%.0fs)", h, m, s, totalSeconds);
		} else {
			out.Format(L"%llum %02llus (%.0fs)", m, s, totalSeconds);
		}
		return out;
	}

	CStringW BuildFormatSummary(const StreamMetadataInfo& meta)
	{
		CStringW fmt = !meta.containerFormat.IsEmpty()
			? meta.containerFormat
			: (!meta.contentType.IsEmpty() ? meta.contentType : CStringW(L"Unknown container"));

		if (!meta.videoCodec.IsEmpty()) {
			fmt += L" | " + meta.videoCodec;
			if (meta.videoWidth > 0 && meta.videoHeight > 0) {
				CStringW res;
				res.Format(L" %ux%u", meta.videoWidth, meta.videoHeight);
				fmt += res;
			}
		}
		if (!meta.audioCodec.IsEmpty()) {
			fmt += L" | " + meta.audioCodec;
		}
		return fmt;
	}

	CStringW ResolveMovieDisplayName(const StreamMetadataInfo& meta, const CStringW& rawUrl)
	{
		CStringW title = meta.movieTitle;
		title.Trim();
		CStringW fname = meta.displayFilename;
		fname.Trim();

		if (!title.IsEmpty() && !fname.IsEmpty() && title.CompareNoCase(fname) != 0) {
			CStringW combined;
			combined.Format(L"%s (%s)", title.GetString(), fname.GetString());
			return combined;
		}
		if (!title.IsEmpty()) {
			return title;
		}
		if (!fname.IsEmpty()) {
			return fname;
		}
		return CStreamClient::ExtractDisplayFilename(rawUrl, &meta);
	}

	CStringW JoinTrackLines(const std::vector<CStringW>& tracks, LPCWSTR emptyLabel)
	{
		if (tracks.empty()) {
			return CStringW(emptyLabel);
		}
		CStringW out;
		for (size_t i = 0; i < tracks.size(); ++i) {
			if (i > 0) {
				out += L"\r\n";
			}
			CStringW line;
			line.Format(L"%zu. %s", i + 1, tracks[i].GetString());
			out += line;
		}
		return out;
	}

	CStringW SummarizeTrackListInline(const std::vector<CStringW>& tracks, LPCWSTR kind, LPCWSTR emptyText)
	{
		if (tracks.empty()) {
			CStringW out;
			out.Format(L"%s: %s", kind, emptyText);
			return out;
		}
		CStringW out;
		out.Format(L"%s (%zu): ", kind, tracks.size());
		const size_t showMax = (tracks.size() < 2) ? tracks.size() : 2;
		for (size_t i = 0; i < showMax; ++i) {
			if (i > 0) {
				out += L", ";
			}
			out += tracks[i];
		}
		if (tracks.size() > showMax) {
			CStringW more;
			more.Format(L" +%zu more", tracks.size() - showMax);
			out += more;
		}
		return out;
	}
}

CStreamDlg::CStreamDlg(CMainFrame* pMainFrame, CWnd* pParent)
	: CResizableDialog(CStreamDlg::IDD, pParent)
	, m_pMainFrame(pMainFrame)
{
	m_hIcon = static_cast<HICON>(LoadImageW(AfxGetInstanceHandle(), MAKEINTRESOURCEW(IDR_MAINFRAME), IMAGE_ICON, 0, 0, LR_DEFAULTSIZE));
}

CStreamDlg::~CStreamDlg()
{
	m_closing.store(true);
	CancelAutoProbe();
	JoinAutoProbeThread();
	JoinProbeThread();
	StopWarmClient();
	RestoreActiveStreamBandwidth();
	if (m_hIcon) {
		DestroyIcon(m_hIcon);
	}
}

void CStreamDlg::StopWarmClient()
{
	if (m_warmClient) {
		m_warmClient->StopSession();
		m_warmClient.reset();
	}
	m_warmBridgeUrl.Empty();
	m_warmMetrics = {};
}

ULONGLONG CStreamDlg::ComputeDualStreamHalfRateBps()
{
	if (!m_pMainFrame || !m_pMainFrame->IsStreamSessionActive()) {
		return 0;
	}
	if (m_bDualStreamThrottled && m_capturedBaseHalfBps > 0) {
		return m_capturedBaseHalfBps;
	}
	StreamMetricsInfo cur = m_pMainFrame->GetActiveStreamMetrics();
	if (cur.rxBytesPerSec <= 1024.0) {
		m_pMainFrame->QueryActiveStreamMetrics(cur);
	}
	double baseRate = cur.rxBytesPerSec;
	if (baseRate <= 1024.0) {
		const StreamMetadataInfo& meta = m_pMainFrame->GetActiveStreamMeta();
		if (meta.hasContentLength && meta.contentLength > 0 && meta.hasDuration && meta.durationSeconds > 1.0) {
			baseRate = (static_cast<double>(meta.contentLength) / meta.durationSeconds) * 2.0;
		} else {
			baseRate = 8.0 * 1024.0 * 1024.0;
		}
	}
	m_capturedBaseHalfBps = std::max<ULONGLONG>(512ULL * 1024ULL, static_cast<ULONGLONG>(baseRate * 0.5));
	return m_capturedBaseHalfBps;
}

void CStreamDlg::RestoreActiveStreamBandwidth()
{
	if (m_bDualStreamThrottled && m_pMainFrame && m_pMainFrame->IsStreamSessionActive()) {
		m_pMainFrame->SetActiveStreamBandwidthLimit(0);
	}
	m_bDualStreamThrottled = false;
	m_capturedBaseHalfBps = 0;
}

void CStreamDlg::JoinProbeThread()
{
	m_closing.store(true);
	if (m_probeThread.joinable()) {
		m_probeThread.join();
	}
}

void CStreamDlg::JoinAutoProbeThread()
{
	m_autoProbeCancel.store(true);
	if (m_autoProbeThread.joinable()) {
		m_autoProbeThread.join();
	}
}

void CStreamDlg::CancelAutoProbe()
{
	if (::IsWindow(m_hWnd)) {
		KillTimer(TIMER_DLG_AUTOPROBE);
	}
	m_autoProbeCancel.store(true);
	m_autoProbing.store(false);
}

void CStreamDlg::DoDataExchange(CDataExchange* pDX)
{
	__super::DoDataExchange(pDX);
	DDX_Control(pDX, IDC_STREAM_URL_EDIT, m_urlEdit);
	DDX_Control(pDX, IDC_STREAM_AUTH_EDIT, m_authEdit);
	DDX_Control(pDX, IDC_STREAM_HEADERS_EDIT, m_extraHeadersEdit);
	DDX_Control(pDX, IDC_STREAM_HEADROOM_COMBO, m_headroomCombo);
}

BEGIN_MESSAGE_MAP(CStreamDlg, CResizableDialog)
	ON_EN_CHANGE(IDC_STREAM_URL_EDIT, OnEnChangeUrl)
	ON_EN_CHANGE(IDC_STREAM_AUTH_EDIT, OnEnChangeHeaders)
	ON_EN_CHANGE(IDC_STREAM_HEADERS_EDIT, OnEnChangeHeaders)
	ON_BN_CLICKED(IDC_STREAM_TAB_URL, OnBnClickedTabUrl)
	ON_BN_CLICKED(IDC_STREAM_TAB_INFO, OnBnClickedTabInfo)
	ON_BN_CLICKED(IDC_STREAM_TAB_ADV, OnBnClickedTabAdvanced)
	ON_BN_CLICKED(IDC_STREAM_TAB_HUD, OnBnClickedTabHud)
	ON_BN_CLICKED(IDC_STREAM_HUD_SHOW, OnBnClickedHudToggle)
	ON_BN_CLICKED(IDC_STREAM_HUD_DL, OnBnClickedHudToggle)
	ON_BN_CLICKED(IDC_STREAM_HUD_FWD, OnBnClickedHudToggle)
	ON_BN_CLICKED(IDC_STREAM_HUD_PING, OnBnClickedHudToggle)
	ON_BN_CLICKED(IDC_STREAM_HUD_UL, OnBnClickedHudToggle)
	ON_BN_CLICKED(IDC_STREAM_HUD_BUF, OnBnClickedHudToggle)
	ON_BN_CLICKED(IDC_STREAM_HUD_ALL, OnBnClickedHudSelectAll)
	ON_BN_CLICKED(IDC_STREAM_HUD_HIDE, OnBnClickedHudHideAll)
	ON_CBN_SELCHANGE(IDC_STREAM_HEADROOM_COMBO, OnCbnSelChangeEstimate)
	ON_BN_CLICKED(IDOK, OnBnClickedOk)
	ON_BN_CLICKED(IDC_STREAM_OPEN_FILE_BTN, OnBnClickedOpenFile)
	ON_BN_CLICKED(IDC_STREAM_STOP_BTN, OnBnClickedStopStream)
	ON_BN_CLICKED(IDCANCEL, OnBnClickedCancel)
	ON_NOTIFY(NM_CLICK, IDC_STREAM_CREDIT_LINK, OnTelegramCodeEc)
	ON_NOTIFY(NM_RETURN, IDC_STREAM_CREDIT_LINK, OnTelegramCodeEc)
	ON_WM_TIMER()
	ON_WM_DESTROY()
	ON_MESSAGE(WM_STREAM_PROBE_DONE, OnStreamProbeDone)
	ON_MESSAGE(WM_STREAM_AUTOPROBE_DONE, OnStreamAutoProbeDone)
END_MESSAGE_MAP()

BOOL CStreamDlg::OnInitDialog()
{
	__super::OnInitDialog();
	StreamLogger::LogAction(L"dialog", L"opened CStreamDlg");

	if (m_hIcon) {
		if (auto* pStat = static_cast<CStatic*>(GetDlgItem(IDC_MAINFRAME_ICON))) {
			pStat->SetIcon(m_hIcon);
		}
	}

	for (const auto& preset : kHeadroomPresets) {
		m_headroomCombo.AddString(preset.label);
	}
	m_headroomCombo.SetCurSel(1);

	m_urlEdit.SetCueBanner(L"https://example.com/movie-remux.mkv");
	m_authEdit.SetCueBanner(L"Bearer ... (optional, session memory only)");
	m_extraHeadersEdit.SetCueBanner(L"Cookie or custom header (session memory only)");

	AddAnchor(IDC_MAINFRAME_ICON, TOP_LEFT);
	AddAnchor(IDC_STREAM_HEADER_TITLE, TOP_LEFT, TOP_RIGHT);
	AddAnchor(IDC_STREAM_CREDIT_LINK, TOP_RIGHT);
	AddAnchor(IDC_STREAM_HEADER_SUB, TOP_LEFT, TOP_RIGHT);
	AddAnchor(IDC_STREAM_URL_EDIT, TOP_LEFT, TOP_RIGHT);
	AddAnchor(IDC_STREAM_PANEL_BOX, TOP_LEFT, BOTTOM_RIGHT);
	AddAnchor(IDC_STREAM_VALIDATION_TEXT, TOP_LEFT, TOP_RIGHT);
	AddAnchor(IDC_STREAM_STATUS_TEXT, TOP_LEFT, BOTTOM_RIGHT);
	AddAnchor(IDC_STREAM_SECURITY_NOTE, BOTTOM_LEFT, BOTTOM_RIGHT);
	AddAnchor(IDC_STREAM_INFO_EXPLAIN, TOP_LEFT, TOP_RIGHT);
	AddAnchor(IDC_STREAM_INFO_TITLE_VAL, TOP_LEFT, TOP_RIGHT);
	AddAnchor(IDC_STREAM_INFO_SIZE_VAL, TOP_LEFT, TOP_RIGHT);
	AddAnchor(IDC_STREAM_INFO_DUR_VAL, TOP_LEFT, TOP_RIGHT);
	AddAnchor(IDC_STREAM_INFO_FMT_VAL, TOP_LEFT, TOP_RIGHT);
	AddAnchor(IDC_STREAM_INFO_AUDIO_VAL, TOP_LEFT, TOP_RIGHT);
	AddAnchor(IDC_STREAM_INFO_SUBS_VAL, TOP_LEFT, TOP_RIGHT);
	AddAnchor(IDC_STREAM_INFO_AVG_VAL, TOP_LEFT, TOP_RIGHT);
	AddAnchor(IDC_STREAM_INFO_TARGET_VAL, TOP_LEFT, TOP_RIGHT);
	AddAnchor(IDC_STREAM_INFO_RANGE_VAL, TOP_LEFT, TOP_RIGHT);
	AddAnchor(IDC_STREAM_INFO_FOOTNOTE, BOTTOM_LEFT, BOTTOM_RIGHT);
	AddAnchor(IDC_STREAM_AUTH_EDIT, TOP_LEFT, TOP_RIGHT);
	AddAnchor(IDC_STREAM_HEADERS_EDIT, TOP_LEFT, TOP_RIGHT);
	AddAnchor(IDC_STREAM_ADV_NOTE, BOTTOM_LEFT, BOTTOM_RIGHT);
	AddAnchor(IDC_STREAM_HUD_NOTE, BOTTOM_LEFT, BOTTOM_RIGHT);
	AddAnchor(IDC_STREAM_LIVE_RX, BOTTOM_LEFT);
	AddAnchor(IDC_STREAM_LIVE_TX, BOTTOM_RIGHT);
	AddAnchor(IDC_STREAM_STOP_BTN, BOTTOM_LEFT);
	AddAnchor(IDC_STREAM_OPEN_FILE_BTN, BOTTOM_LEFT);
	AddAnchor(IDOK, BOTTOM_RIGHT);
	AddAnchor(IDCANCEL, BOTTOM_RIGHT);

	CRect r;
	GetWindowRect(&r);
	SetMinTrackSize(r.Size());

	SyncHudControlsFromSettings();
	SetPanelMode(PanelMode::Url);
	UpdateUrlValidation();
	UpdateBandwidthEstimate();
	UpdateStatusSummary();
	UpdateLiveMetricsDisplay();

	const bool streamActive = (m_pMainFrame && m_pMainFrame->IsStreamSessionActive());
	if (CWnd* pStopBtn = GetDlgItem(IDC_STREAM_STOP_BTN)) {
		pStopBtn->EnableWindow(streamActive ? TRUE : FALSE);
		pStopBtn->ShowWindow(streamActive ? SW_SHOW : SW_HIDE);
	}
	if (streamActive) {
		SetTimer(TIMER_DLG_METRICS, 1000, nullptr);
	}

	DarkTheme::ThemeDialog(GetSafeHwnd());
	return TRUE;
}

void CStreamDlg::SetPanelMode(PanelMode mode)
{
	m_mode = mode;

	const int urlShow = (mode == PanelMode::Url) ? SW_SHOW : SW_HIDE;
	const int infoShow = (mode == PanelMode::Info) ? SW_SHOW : SW_HIDE;
	const int advShow = (mode == PanelMode::Advanced) ? SW_SHOW : SW_HIDE;
	const int hudShow = (mode == PanelMode::Hud) ? SW_SHOW : SW_HIDE;

	constexpr UINT urlControls[] = {
		IDC_STREAM_VALIDATION_TEXT,
		IDC_STREAM_STATUS_TEXT,
		IDC_STREAM_SECURITY_NOTE
	};
	constexpr UINT infoControls[] = {
		IDC_STREAM_INFO_EXPLAIN,
		IDC_STREAM_INFO_TITLE_LABEL,
		IDC_STREAM_INFO_TITLE_VAL,
		IDC_STREAM_INFO_SIZE_LABEL,
		IDC_STREAM_INFO_SIZE_VAL,
		IDC_STREAM_INFO_DUR_LABEL,
		IDC_STREAM_INFO_DUR_VAL,
		IDC_STREAM_INFO_FMT_LABEL,
		IDC_STREAM_INFO_FMT_VAL,
		IDC_STREAM_INFO_AUDIO_LABEL,
		IDC_STREAM_INFO_AUDIO_VAL,
		IDC_STREAM_INFO_SUBS_LABEL,
		IDC_STREAM_INFO_SUBS_VAL,
		IDC_STREAM_HEADROOM_LABEL,
		IDC_STREAM_HEADROOM_COMBO,
		IDC_STREAM_INFO_AVG_LABEL,
		IDC_STREAM_INFO_AVG_VAL,
		IDC_STREAM_INFO_TARGET_LABEL,
		IDC_STREAM_INFO_TARGET_VAL,
		IDC_STREAM_INFO_RANGE_LABEL,
		IDC_STREAM_INFO_RANGE_VAL,
		IDC_STREAM_INFO_FOOTNOTE
	};
	constexpr UINT advControls[] = {
		IDC_STREAM_AUTH_LABEL,
		IDC_STREAM_AUTH_EDIT,
		IDC_STREAM_HEADERS_LABEL,
		IDC_STREAM_HEADERS_EDIT,
		IDC_STREAM_ADV_NOTE
	};
	constexpr UINT hudControls[] = {
		IDC_STREAM_HUD_SHOW,
		IDC_STREAM_HUD_DL,
		IDC_STREAM_HUD_FWD,
		IDC_STREAM_HUD_PING,
		IDC_STREAM_HUD_UL,
		IDC_STREAM_HUD_BUF,
		IDC_STREAM_HUD_ALL,
		IDC_STREAM_HUD_HIDE,
		IDC_STREAM_HUD_NOTE
	};

	for (const UINT id : urlControls) {
		if (CWnd* pWnd = GetDlgItem(id)) {
			pWnd->ShowWindow(urlShow);
		}
	}
	for (const UINT id : infoControls) {
		if (CWnd* pWnd = GetDlgItem(id)) {
			pWnd->ShowWindow(infoShow);
		}
	}
	for (const UINT id : advControls) {
		if (CWnd* pWnd = GetDlgItem(id)) {
			pWnd->ShowWindow(advShow);
		}
	}
	for (const UINT id : hudControls) {
		if (CWnd* pWnd = GetDlgItem(id)) {
			pWnd->ShowWindow(hudShow);
		}
	}

	if (CWnd* pBox = GetDlgItem(IDC_STREAM_PANEL_BOX)) {
		if (mode == PanelMode::Url) {
			pBox->SetWindowTextW(L"Connection & Auto-Detection");
		} else if (mode == PanelMode::Info) {
			pBox->SetWindowTextW(L"Auto-Detected Playback Requirements");
		} else if (mode == PanelMode::Advanced) {
			pBox->SetWindowTextW(L"Advanced request headers (optional, memory-only)");
		} else {
			pBox->SetWindowTextW(L"Top-Right Bar HUD Customization");
		}
	}
}

bool CStreamDlg::ValidateStreamUrl(const CStringW& rawUrl, CStringW& outReason) const
{
	CStringW trimmed(rawUrl);
	trimmed.Trim();

	if (trimmed.IsEmpty()) {
		outReason = L"Paste an http:// or https:// direct media URL.";
		return false;
	}

	for (int i = 0; i < trimmed.GetLength(); ++i) {
		const wchar_t ch = trimmed[i];
		if (ch <= 0x20 || ch == 0x7F) {
			outReason = L"URL contains whitespace or control characters.";
			return false;
		}
	}

	CUrlParser parser;
	if (!parser.Parse(trimmed) || !parser.IsValid()) {
		outReason = L"URL syntax is invalid.";
		return false;
	}

	const INTERNET_SCHEME scheme = parser.GetScheme();
	if (scheme != INTERNET_SCHEME_HTTP && scheme != INTERNET_SCHEME_HTTPS) {
		outReason = L"Only http:// and https:// URLs are permitted.";
		return false;
	}

	if (parser.GetHostNameLength() == 0) {
		outReason = L"URL is missing a host name.";
		return false;
	}

	outReason = (scheme == INTERNET_SCHEME_HTTPS)
		? L"Syntax valid (HTTPS). Auto-probing via local Rust engine..."
		: L"Syntax valid (HTTP). Auto-probing via local Rust engine...";
	return true;
}

CStringW CStreamDlg::BuildRequestKey() const
{
	CStringW u, a, h;
	if (::IsWindow(m_urlEdit.m_hWnd)) {
		m_urlEdit.GetWindowTextW(u);
		u.Trim();
	}
	if (::IsWindow(m_authEdit.m_hWnd)) {
		m_authEdit.GetWindowTextW(a);
		a.Trim();
	}
	if (::IsWindow(m_extraHeadersEdit.m_hWnd)) {
		m_extraHeadersEdit.GetWindowTextW(h);
		h.Trim();
	}
	CStringW combined;
	combined.Format(L"%s|%zu|%zu", u.GetString(), std::hash<std::wstring>{}(a.GetString()), std::hash<std::wstring>{}(h.GetString()));
	return combined;
}

void CStreamDlg::UpdateUrlValidation()
{
	CStringW rawUrl;
	m_urlEdit.GetWindowTextW(rawUrl);

	CStringW reason;
	m_urlValid = ValidateStreamUrl(rawUrl, reason);

	if (m_urlValid && m_hasAutoProbe && m_autoProbedKey == BuildRequestKey()) {
		reason = (m_warmClient && m_warmClient->IsRunning())
			? L"URL hot-started & auto-detected. Click Play for instant playback."
			: L"URL validated & auto-detected. Ready to Play.";
	}

	if (CWnd* pVal = GetDlgItem(IDC_STREAM_VALIDATION_TEXT)) {
		pVal->SetWindowTextW(reason);
	}
	if (CWnd* pPlay = GetDlgItem(IDOK)) {
		pPlay->EnableWindow((m_urlValid && !m_probing.load()) ? TRUE : FALSE);
	}
}

void CStreamDlg::ScheduleAutoProbe()
{
	if (!::IsWindow(m_hWnd)) {
		return;
	}
	KillTimer(TIMER_DLG_AUTOPROBE);

	m_hasAutoProbe = false;
	m_playPending = false;
	m_autoProbeError.Empty();
	m_autoProbedKey.Empty();
	m_autoProbedMeta = StreamMetadataInfo{};
	StopWarmClient();

	if (!m_urlValid || m_probing.load()) {
		RestoreActiveStreamBandwidth();
		UpdateStatusSummary();
		UpdateBandwidthEstimate();
		UpdateLiveMetricsDisplay();
		return;
	}

	SetTimer(TIMER_DLG_AUTOPROBE, 220, nullptr);
	if (CWnd* pStatus = GetDlgItem(IDC_STREAM_STATUS_TEXT)) {
		pStatus->SetWindowTextW(L"Detecting movie name, audio/subtitle tracks, and starting hot-start buffer...");
	}
	UpdateBandwidthEstimate();
}

void CStreamDlg::StartAutoProbe()
{
	KillTimer(TIMER_DLG_AUTOPROBE);
	if (!m_urlValid || m_closing.load()) {
		return;
	}

	CStringW rawUrl, auth, extra;
	m_urlEdit.GetWindowTextW(rawUrl);
	rawUrl.Trim();
	m_authEdit.GetWindowTextW(auth);
	m_extraHeadersEdit.GetWindowTextW(extra);

	const CStringW key = BuildRequestKey();
	if (m_hasAutoProbe && m_autoProbedKey == key && m_warmClient && m_warmClient->IsRunning()) {
		return;
	}

	JoinAutoProbeThread();
	StopWarmClient();
	m_autoProbeCancel.store(false);
	m_autoProbing.store(true);
	const ULONGLONG seq = ++m_autoProbeSeq;

	CStringW logMsg;
	logMsg.Format(L"hot-start probe seq=%llu url=%s", seq, StreamLogger::RedactUrl(rawUrl).GetString());
	StreamLogger::LogAction(L"dialog", logMsg);

	UpdateStatusSummary();
	UpdateBandwidthEstimate();

	const ULONGLONG halfRateBps = ComputeDualStreamHalfRateBps();
	if (halfRateBps > 0 && m_pMainFrame && m_pMainFrame->SetActiveStreamBandwidthLimit(halfRateBps)) {
		m_bDualStreamThrottled = true;
		CStringW thrLog;
		thrLog.Format(L"dual-stream active playback + hot-start half-speed limit=%llu B/s", halfRateBps);
		StreamLogger::LogAction(L"dialog", thrLog);
	}

	const HWND hDlg = GetSafeHwnd();
	m_autoProbeThread = std::thread([this, hDlg, seq, key, rawUrl, auth, extra, halfRateBps]() {
		auto res = std::make_unique<AutoProbeResult>();
		res->seq = seq;
		res->requestKey = key;
		res->client = std::make_unique<CStreamClient>();
		res->success = res->client->StartSession(
			rawUrl,
			auth,
			extra,
			res->bridgeUrl,
			res->meta,
			res->error,
			&m_autoProbeCancel,
			halfRateBps);

		if (!res->success && res->client) {
			res->client->StopSession();
			res->client.reset();
		}

		if (!m_closing.load() && ::IsWindow(hDlg)) {
			::PostMessageW(hDlg, WM_STREAM_AUTOPROBE_DONE, 0, reinterpret_cast<LPARAM>(res.release()));
		} else if (res->client) {
			res->client->StopSession();
		}
	});
}

LRESULT CStreamDlg::OnStreamAutoProbeDone(WPARAM, LPARAM lParam)
{
	std::unique_ptr<AutoProbeResult> res(reinterpret_cast<AutoProbeResult*>(lParam));
	if (m_autoProbeThread.joinable()) {
		m_autoProbeThread.join();
	}
	m_autoProbing.store(false);

	if (!res || m_closing.load() || res->seq != m_autoProbeSeq || res->requestKey != BuildRequestKey()) {
		if (res && res->client) {
			res->client->StopSession();
		}
		m_playPending = false;
		m_probing.store(false);
		return 0;
	}

	if (res->success && res->client && res->client->IsRunning()) {
		StopWarmClient();
		m_hasAutoProbe = true;
		m_autoProbedKey = res->requestKey;
		m_warmClient = std::move(res->client);
		m_warmBridgeUrl = res->bridgeUrl;
		m_autoProbedMeta = res->meta;
		m_autoProbeError.Empty();
		SetTimer(TIMER_DLG_METRICS, 500, nullptr);

		if (m_playPending) {
			m_playPending = false;
			m_probing.store(false);
			CStringW rawUrl;
			m_urlEdit.GetWindowTextW(rawUrl);
			rawUrl.Trim();
			const CStringW displayTitle = CStreamClient::ExtractDisplayFilename(rawUrl, &m_autoProbedMeta);
			m_bDualStreamThrottled = false;
			m_capturedBaseHalfBps = 0;
			if (m_pMainFrame) {
				m_pMainFrame->LaunchNetworkStream(
					std::move(m_warmClient),
					m_warmBridgeUrl,
					m_autoProbedMeta,
					displayTitle);
			} else {
				StopWarmClient();
			}
			m_warmBridgeUrl.Empty();
			OnOK();
			return 0;
		}
	} else {
		m_hasAutoProbe = false;
		m_autoProbedKey.Empty();
		m_playPending = false;
		m_probing.store(false);
		StopWarmClient();
		RestoreActiveStreamBandwidth();
		m_autoProbeError = res->error;
	}

	UpdateUrlValidation();
	UpdateStatusSummary();
	UpdateBandwidthEstimate();
	UpdateLiveMetricsDisplay();
	return 0;
}

void CStreamDlg::UpdateStatusSummary()
{
	CWnd* pStatus = GetDlgItem(IDC_STREAM_STATUS_TEXT);
	if (!pStatus) {
		return;
	}

	if (m_probing.load()) {
		pStatus->SetWindowTextW(L"Launching instant playback on warm Rust bridge...");
		return;
	}

	if (m_autoProbing.load()) {
		pStatus->SetWindowTextW(L"Hot-starting stream: detecting movie name, audio/subtitle tracks, duration, and pre-loading initial video in RAM...");
		return;
	}

	const bool streamActive = (m_pMainFrame && m_pMainFrame->IsStreamSessionActive());
	const StreamMetadataInfo* pMeta = nullptr;
	if (m_hasAutoProbe && m_autoProbedKey == BuildRequestKey()) {
		pMeta = &m_autoProbedMeta;
	} else if (streamActive) {
		pMeta = &m_pMainFrame->GetActiveStreamMeta();
	}

	if (pMeta && pMeta->valid) {
		CStringW rawUrl;
		if (::IsWindow(m_urlEdit.m_hWnd)) {
			m_urlEdit.GetWindowTextW(rawUrl);
			rawUrl.Trim();
		}
		const CStringW movieTxt = ResolveMovieDisplayName(*pMeta, rawUrl);
		const CStringW sizeTxt = pMeta->hasContentLength ? FormatShortSize(pMeta->contentLength) : L"Unknown size";
		const double durSecs = pMeta->hasDuration ? pMeta->durationSeconds : (streamActive ? static_cast<double>(m_pMainFrame->GetActiveDurationSeconds()) : 0.0);
		const CStringW durTxt = FormatDurationHms(durSecs);
		const CStringW fmtTxt = BuildFormatSummary(*pMeta);
		const CStringW audioTxt = SummarizeTrackListInline(pMeta->audioTracks, L"Audio", L"Auto");
		const CStringW subTxt = SummarizeTrackListInline(pMeta->subtitleTracks, L"Subtitles", L"None");
		const CStringW rangeTxt = pMeta->rangeVerified ? L"206 Verified (Seekable)" : L"Sequential only (no HTTP Range)";

		CStringW speedLine(L"Speed: Waiting for duration metadata");
		if (pMeta->hasContentLength && pMeta->contentLength > 0 && durSecs > 0.0) {
			const int headIdx = m_headroomCombo.GetCurSel();
			const double mult = (headIdx >= 0 && headIdx < static_cast<int>(std::size(kHeadroomPresets)))
				? kHeadroomPresets[headIdx].multiplier
				: 1.5;
			const double avgMbps = (static_cast<double>(pMeta->contentLength) * 8.0) / durSecs / 1000000.0;
			const double avgMBps = static_cast<double>(pMeta->contentLength) / durSecs / 1000000.0;
			const double tgtMbps = avgMbps * mult;
			speedLine.Format(L"Avg: %.2f Mbps (%.2f MB/s) | Target (%.2fx): %.2f Mbps", avgMbps, avgMBps, mult, tgtMbps);
		}

		CStringW hotLine;
		if (m_warmClient && m_warmClient->IsRunning()) {
			const double bufMB = static_cast<double>(m_warmMetrics.bufferedBytes) / 1000000.0;
			hotLine.Format(L"Hot-Start Ready: %.1f MB pre-buffered in RAM (Click Play for instant start)", bufMB);
		} else {
			hotLine = L"Ready to play.";
		}

		CStringW summary;
		summary.Format(
			L"Name: %s\r\nMedia: %s\r\n%s\r\n%s\r\nSize: %s | Duration: %s | %s\r\n%s\r\n%s",
			movieTxt.GetString(),
			fmtTxt.GetString(),
			audioTxt.GetString(),
			subTxt.GetString(),
			sizeTxt.GetString(),
			durTxt.GetString(),
			rangeTxt.GetString(),
			speedLine.GetString(),
			hotLine.GetString());
		pStatus->SetWindowTextW(summary);
		return;
	}

	if (!m_autoProbeError.IsEmpty()) {
		CStringW errMsg;
		errMsg.Format(L"Auto-probe failed: %s", m_autoProbeError.GetString());
		pStatus->SetWindowTextW(errMsg);
		return;
	}

	pStatus->SetWindowTextW(L"Ready. Paste a direct media URL above to auto-detect name, tracks, speed, and hot-start.");
}

void CStreamDlg::UpdateBandwidthEstimate()
{
	const int headIdx = m_headroomCombo.GetCurSel();
	const double headroom = (headIdx >= 0 && headIdx < static_cast<int>(std::size(kHeadroomPresets)))
		? kHeadroomPresets[headIdx].multiplier
		: 1.50;

	const bool streamActive = (m_pMainFrame && m_pMainFrame->IsStreamSessionActive());
	if (CWnd* pStopBtn = GetDlgItem(IDC_STREAM_STOP_BTN)) {
		pStopBtn->EnableWindow(streamActive ? TRUE : FALSE);
		pStopBtn->ShowWindow(streamActive ? SW_SHOW : SW_HIDE);
	}

	const StreamMetadataInfo* pMeta = nullptr;
	if (m_hasAutoProbe && m_autoProbedKey == BuildRequestKey()) {
		pMeta = &m_autoProbedMeta;
	} else if (streamActive) {
		pMeta = &m_pMainFrame->GetActiveStreamMeta();
	}

	CStringW titleStr(m_autoProbing.load() ? L"Detecting..." : L"Waiting for URL");
	CStringW sizeStr(m_autoProbing.load() ? L"Probing..." : L"Waiting for URL");
	CStringW durStr(m_autoProbing.load() ? L"Probing..." : L"Waiting for URL");
	CStringW fmtStr(m_autoProbing.load() ? L"Probing..." : L"-");
	CStringW audioStr(m_autoProbing.load() ? L"Detecting audio tracks..." : L"-");
	CStringW subsStr(m_autoProbing.load() ? L"Detecting subtitles..." : L"-");
	CStringW avgStr(L"-");
	CStringW targetStr(L"-");
	CStringW rangeLabel(m_autoProbing.load() ? L"Probing..." : L"Not probed yet");
	CStringW footnote(L"Paste a valid media URL to automatically detect all stream metrics.");

	if (pMeta && pMeta->valid) {
		CStringW rawUrl;
		if (::IsWindow(m_urlEdit.m_hWnd)) {
			m_urlEdit.GetWindowTextW(rawUrl);
			rawUrl.Trim();
		}
		titleStr = ResolveMovieDisplayName(*pMeta, rawUrl);
		sizeStr = pMeta->hasContentLength
			? FormatDecimalSize(pMeta->contentLength)
			: L"Unknown (no Content-Length)";

		double durSecs = pMeta->hasDuration ? pMeta->durationSeconds : 0.0;
		if (durSecs <= 0.0 && streamActive) {
			durSecs = static_cast<double>(m_pMainFrame->GetActiveDurationSeconds());
		}

		durStr = (durSecs > 0.0) ? FormatDurationHms(durSecs) : L"Unknown (container lacks duration)";
		fmtStr = BuildFormatSummary(*pMeta);
		audioStr = JoinTrackLines(pMeta->audioTracks, L"No audio track list parsed (DirectShow will enumerate)");
		subsStr = JoinTrackLines(pMeta->subtitleTracks, L"No embedded subtitle tracks detected");
		rangeLabel = pMeta->rangeVerified
			? L"206 Verified (Seekable)"
			: L"No Range support (Sequential only)";

		if (pMeta->hasContentLength && pMeta->contentLength > 0 && durSecs > 0.0) {
			const double avgMbps = (static_cast<double>(pMeta->contentLength) * 8.0) / durSecs / 1000000.0;
			const double avgMBps = static_cast<double>(pMeta->contentLength) / durSecs / 1000000.0;
			const double targetMbps = avgMbps * headroom;
			const double targetMBps = avgMBps * headroom;

			avgStr.Format(L"%.2f Mbps (%.2f MB/s)", avgMbps, avgMBps);
			targetStr.Format(L"%.2f Mbps (%.2f MB/s)", targetMbps, targetMBps);
			footnote.Format(
				L"Measured %s over %s (%.2fx headroom). Buffer: RAM-only (0 disk writes, 20s past eviction).",
				FormatShortSize(pMeta->contentLength).GetString(),
				FormatDurationHms(durSecs).GetString(),
				headroom);
		} else {
			avgStr = L"Requires both size and duration";
			targetStr = L"Unavailable until duration known";
			footnote = L"RAM-only buffer (0 disk writes). DirectShow will discover remaining stream timing on playback.";
		}
	} else if (!m_autoProbeError.IsEmpty()) {
		rangeLabel = L"Probe failed";
		footnote.Format(L"Probe error: %s", m_autoProbeError.GetString());
	}

	if (CWnd* p = GetDlgItem(IDC_STREAM_INFO_TITLE_VAL)) p->SetWindowTextW(titleStr);
	if (CWnd* p = GetDlgItem(IDC_STREAM_INFO_SIZE_VAL)) p->SetWindowTextW(sizeStr);
	if (CWnd* p = GetDlgItem(IDC_STREAM_INFO_DUR_VAL)) p->SetWindowTextW(durStr);
	if (CWnd* p = GetDlgItem(IDC_STREAM_INFO_FMT_VAL)) p->SetWindowTextW(fmtStr);
	if (CWnd* p = GetDlgItem(IDC_STREAM_INFO_AUDIO_VAL)) p->SetWindowTextW(audioStr);
	if (CWnd* p = GetDlgItem(IDC_STREAM_INFO_SUBS_VAL)) p->SetWindowTextW(subsStr);
	if (CWnd* p = GetDlgItem(IDC_STREAM_INFO_AVG_VAL)) p->SetWindowTextW(avgStr);
	if (CWnd* p = GetDlgItem(IDC_STREAM_INFO_TARGET_VAL)) p->SetWindowTextW(targetStr);
	if (CWnd* p = GetDlgItem(IDC_STREAM_INFO_RANGE_VAL)) p->SetWindowTextW(rangeLabel);
	if (CWnd* p = GetDlgItem(IDC_STREAM_INFO_FOOTNOTE)) p->SetWindowTextW(footnote);
}

void CStreamDlg::UpdateLiveMetricsDisplay()
{
	CStringW rxText(L"Ping: -- | DL: 0.0 Mbps (0.00 MB/s)");
	CStringW txText(L"UL: 0.0 KB/s | Fwd: 0 MB | Buf: 0.0 MB");

	const bool streamActive = (m_pMainFrame && m_pMainFrame->IsStreamSessionActive());
	if (CWnd* pStopBtn = GetDlgItem(IDC_STREAM_STOP_BTN)) {
		pStopBtn->EnableWindow(streamActive ? TRUE : FALSE);
		pStopBtn->ShowWindow(streamActive ? SW_SHOW : SW_HIDE);
	}
	if (m_warmClient && m_warmClient->IsRunning()) {
		if (m_warmClient->PollStatus(m_warmMetrics)) {
			const double rxMbps = (m_warmMetrics.rxBytesPerSec * 8.0) / 1000000.0;
			const double rxMBs = m_warmMetrics.rxBytesPerSec / 1000000.0;
			const double txKBs = m_warmMetrics.txBytesPerSec / 1000.0;
			const double bufMB = static_cast<double>(m_warmMetrics.bufferedBytes) / 1000000.0;
			const double fwdMB = static_cast<double>(m_warmMetrics.aheadBytes) / 1000000.0;

			rxText.Format(L"Ping: %llums | DL: %.1f Mbps (%.2f MB/s)", m_warmMetrics.pingMs, rxMbps, rxMBs);
			txText.Format(L"UL: %.1f KB/s | Fwd: %.0f MB | Buf: %.0f MB", txKBs, fwdMB, bufMB);
			if (m_mode == PanelMode::Url && !m_probing.load()) {
				UpdateStatusSummary();
			}
		}
	} else if (streamActive) {
		StreamMetricsInfo m;
		if (m_pMainFrame->QueryActiveStreamMetrics(m)) {
			const double rxMbps = (m.rxBytesPerSec * 8.0) / 1000000.0;
			const double rxMBs = m.rxBytesPerSec / 1000000.0;
			const double txKBs = m.txBytesPerSec / 1000.0;
			const double bufMB = static_cast<double>(m.bufferedBytes) / 1000000.0;
			const double fwdMB = static_cast<double>(m.aheadBytes) / 1000000.0;

			rxText.Format(L"Ping: %llums | DL: %.1f Mbps (%.2f MB/s)", m.pingMs, rxMbps, rxMBs);
			txText.Format(L"UL: %.1f KB/s | Fwd: %.0f MB | Buf: %.0f MB", txKBs, fwdMB, bufMB);
		}
	}

	if (CWnd* pRx = GetDlgItem(IDC_STREAM_LIVE_RX)) {
		pRx->SetWindowTextW(rxText);
	}
	if (CWnd* pTx = GetDlgItem(IDC_STREAM_LIVE_TX)) {
		pTx->SetWindowTextW(txText);
	}
}

void CStreamDlg::OnEnChangeUrl()
{
	UpdateUrlValidation();
	ScheduleAutoProbe();
}

void CStreamDlg::OnEnChangeHeaders()
{
	if (m_urlValid) {
		ScheduleAutoProbe();
	}
}

void CStreamDlg::OnBnClickedTabUrl()
{
	UpdateStatusSummary();
	SyncHudControlsFromSettings();
	SetPanelMode(PanelMode::Url);
}

void CStreamDlg::OnBnClickedTabInfo()
{
	UpdateBandwidthEstimate();
	SetPanelMode(PanelMode::Info);
}

void CStreamDlg::OnBnClickedTabAdvanced()
{
	SetPanelMode(PanelMode::Advanced);
}

void CStreamDlg::SyncHudControlsFromSettings()
{
	const CAppSettings& s = AfxGetAppSettings();
	auto setChk = [this](UINT id, bool checked) {
		if (auto* pBtn = static_cast<CButton*>(GetDlgItem(id))) {
			pBtn->SetCheck(checked ? BST_CHECKED : BST_UNCHECKED);
		}
	};
	setChk(IDC_STREAM_HUD_SHOW, s.bStreamHudVisible);
	setChk(IDC_STREAM_HUD_DL,   (s.uStreamHudMask & 0x01U) != 0);
	setChk(IDC_STREAM_HUD_FWD,  (s.uStreamHudMask & 0x02U) != 0);
	setChk(IDC_STREAM_HUD_PING, (s.uStreamHudMask & 0x04U) != 0);
	setChk(IDC_STREAM_HUD_UL,   (s.uStreamHudMask & 0x08U) != 0);
	setChk(IDC_STREAM_HUD_BUF,  (s.uStreamHudMask & 0x10U) != 0);
}

void CStreamDlg::ApplyHudCheckboxesToSettings()
{
	CAppSettings& s = AfxGetAppSettings();
	auto isChk = [this](UINT id) -> bool {
		if (auto* pBtn = static_cast<CButton*>(GetDlgItem(id))) {
			return pBtn->GetCheck() == BST_CHECKED;
		}
		return false;
	};
	s.bStreamHudVisible = isChk(IDC_STREAM_HUD_SHOW);
	UINT mask = 0;
	if (isChk(IDC_STREAM_HUD_DL))   mask |= 0x01U;
	if (isChk(IDC_STREAM_HUD_FWD))  mask |= 0x02U;
	if (isChk(IDC_STREAM_HUD_PING)) mask |= 0x04U;
	if (isChk(IDC_STREAM_HUD_UL))   mask |= 0x08U;
	if (isChk(IDC_STREAM_HUD_BUF))  mask |= 0x10U;
	s.uStreamHudMask = mask;
	if (m_pMainFrame && ::IsWindow(m_pMainFrame->m_hWnd)) {
		m_pMainFrame->FlyBarSetPos();
	}
}

void CStreamDlg::OnBnClickedTabHud()
{
	SyncHudControlsFromSettings();
	SetPanelMode(PanelMode::Hud);
}

void CStreamDlg::OnBnClickedHudToggle()
{
	ApplyHudCheckboxesToSettings();
}

void CStreamDlg::OnBnClickedHudSelectAll()
{
	CAppSettings& s = AfxGetAppSettings();
	s.bStreamHudVisible = true;
	s.uStreamHudMask = 0x1FU;
	SyncHudControlsFromSettings();
	if (m_pMainFrame && ::IsWindow(m_pMainFrame->m_hWnd)) {
		m_pMainFrame->FlyBarSetPos();
	}
}

void CStreamDlg::OnBnClickedHudHideAll()
{
	CAppSettings& s = AfxGetAppSettings();
	s.bStreamHudVisible = false;
	SyncHudControlsFromSettings();
	if (m_pMainFrame && ::IsWindow(m_pMainFrame->m_hWnd)) {
		m_pMainFrame->FlyBarSetPos();
	}
}

void CStreamDlg::OnCbnSelChangeEstimate()
{
	UpdateStatusSummary();
	UpdateBandwidthEstimate();
}

void CStreamDlg::OnBnClickedOk()
{
	if (m_probing.load()) {
		return;
	}
	UpdateUrlValidation();
	if (!m_urlValid) {
		return;
	}

	m_urlEdit.GetWindowTextW(m_url);
	m_url.Trim();
	m_authEdit.GetWindowTextW(m_authHeader);
	m_extraHeadersEdit.GetWindowTextW(m_extraHeaders);

	const CStringW currentKey = BuildRequestKey();
	if (m_hasAutoProbe && m_autoProbedKey == currentKey && m_warmClient && m_warmClient->IsRunning() && !m_warmBridgeUrl.IsEmpty()) {
		KillTimer(TIMER_DLG_METRICS);
		CStringW instantLog;
		instantLog.Format(L"Instant Play on warm hot-start buf=%llu url=%s", m_warmMetrics.bufferedBytes, StreamLogger::RedactUrl(m_url).GetString());
		StreamLogger::LogAction(L"dialog", instantLog);

		const CStringW displayTitle = CStreamClient::ExtractDisplayFilename(m_url, &m_autoProbedMeta);
		m_bDualStreamThrottled = false;
		m_capturedBaseHalfBps = 0;
		if (m_pMainFrame) {
			m_pMainFrame->LaunchNetworkStream(
				std::move(m_warmClient),
				m_warmBridgeUrl,
				m_autoProbedMeta,
				displayTitle);
		} else {
			StopWarmClient();
		}
		m_warmBridgeUrl.Empty();
		OnOK();
		return;
	}

	if (m_autoProbing.load()) {
		m_playPending = true;
		m_probing.store(true);
		if (CWnd* pPlay = GetDlgItem(IDOK)) {
			pPlay->EnableWindow(FALSE);
		}
		SyncHudControlsFromSettings();
	SetPanelMode(PanelMode::Url);
		UpdateStatusSummary();
		return;
	}

	CancelAutoProbe();
	JoinAutoProbeThread();
	StopWarmClient();

	if (m_probeThread.joinable()) {
		m_probeThread.join();
	}

	CStringW clickLog;
	clickLog.Format(L"Play clicked url=%s", StreamLogger::RedactUrl(m_url).GetString());
	StreamLogger::LogAction(L"dialog", clickLog);

	m_probing.store(true);
	if (CWnd* pPlay = GetDlgItem(IDOK)) {
		pPlay->EnableWindow(FALSE);
	}
	SyncHudControlsFromSettings();
	SetPanelMode(PanelMode::Url);
	UpdateStatusSummary();

	const CStringW urlCopy = m_url;
	const CStringW authCopy = m_authHeader;
	const CStringW hdrsCopy = m_extraHeaders;
	const ULONGLONG halfRateBps = ComputeDualStreamHalfRateBps();
	if (halfRateBps > 0 && m_pMainFrame && m_pMainFrame->SetActiveStreamBandwidthLimit(halfRateBps)) {
		m_bDualStreamThrottled = true;
	}
	const HWND hDlg = GetSafeHwnd();

	m_probeThread = std::thread([this, hDlg, urlCopy, authCopy, hdrsCopy, halfRateBps]() {
		auto result = std::make_unique<ProbeResult>();
		result->client = std::make_unique<CStreamClient>();
		result->success = result->client->StartSession(
			urlCopy,
			authCopy,
			hdrsCopy,
			result->bridgeUrl,
			result->meta,
			result->error,
			&m_closing,
			halfRateBps);
		result->displayTitle = CStreamClient::ExtractDisplayFilename(urlCopy, &result->meta);

		if (!m_closing.load() && ::IsWindow(hDlg)) {
			::PostMessageW(hDlg, WM_STREAM_PROBE_DONE, 0, reinterpret_cast<LPARAM>(result.release()));
		}
	});
}

LRESULT CStreamDlg::OnStreamProbeDone(WPARAM, LPARAM lParam)
{
	std::unique_ptr<ProbeResult> result(reinterpret_cast<ProbeResult*>(lParam));
	if (m_probeThread.joinable()) {
		m_probeThread.join();
	}
	m_probing.store(false);
	UpdateUrlValidation();

	if (!result || m_closing.load()) {
		return 0;
	}

	if (!result->success) {
		RestoreActiveStreamBandwidth();
		CStringW errLog;
		errLog.Format(L"Play launch failed: %s", result->error.GetString());
		StreamLogger::LogAction(L"dialog", errLog);
		if (CWnd* pStatus = GetDlgItem(IDC_STREAM_STATUS_TEXT)) {
			CStringW msg;
			msg.Format(L"Connection failed: %s", result->error.GetString());
			pStatus->SetWindowTextW(msg);
		}
		return 0;
	}

	if (m_pMainFrame) {
		m_bDualStreamThrottled = false;
		m_capturedBaseHalfBps = 0;
		m_pMainFrame->LaunchNetworkStream(
			std::move(result->client),
			result->bridgeUrl,
			result->meta,
			result->displayTitle);
	}

	OnOK();
	return 0;
}

void CStreamDlg::OnBnClickedStopStream()
{
	StreamLogger::LogAction(L"dialog", L"Stop Stream clicked");
	if (m_pMainFrame) {
		m_pMainFrame->SendMessageW(WM_COMMAND, ID_FILE_CLOSEMEDIA);
		m_pMainFrame->StopActiveStreamSession();
	}
	KillTimer(TIMER_DLG_METRICS);
	if (CWnd* pStopBtn = GetDlgItem(IDC_STREAM_STOP_BTN)) {
		pStopBtn->EnableWindow(FALSE);
		pStopBtn->ShowWindow(SW_HIDE);
	}
	UpdateStatusSummary();
	UpdateLiveMetricsDisplay();
	UpdateBandwidthEstimate();
}

void CStreamDlg::OnBnClickedOpenFile()
{
	StreamLogger::LogAction(L"dialog", L"Open File clicked");
	m_closing.store(true);
	m_playPending = false;
	CancelAutoProbe();
	JoinAutoProbeThread();
	JoinProbeThread();
	StopWarmClient();
	RestoreActiveStreamBandwidth();
	if (m_pMainFrame && ::IsWindow(m_pMainFrame->m_hWnd)) {
		m_pMainFrame->PostMessageW(WM_COMMAND, ID_FILE_OPENFILEURL);
	}
	OnCancel();
}

void CStreamDlg::OnBnClickedCancel()
{
	StreamLogger::LogAction(L"dialog", L"Cancel clicked");
	m_closing.store(true);
	m_playPending = false;
	CancelAutoProbe();
	if (CWnd* pStatus = GetDlgItem(IDC_STREAM_STATUS_TEXT)) {
		pStatus->SetWindowTextW(L"Cancelling...");
	}
	JoinAutoProbeThread();
	JoinProbeThread();
	StopWarmClient();
	RestoreActiveStreamBandwidth();
	OnCancel();
}

void CStreamDlg::OnTelegramCodeEc(NMHDR* pNMHDR, LRESULT* pResult)
{
	ShellExecuteW(m_hWnd, L"open", L"https://t.me/code_ec", nullptr, nullptr, SW_SHOWDEFAULT);
	if (pResult) {
		*pResult = 0;
	}
}

void CStreamDlg::OnTimer(UINT_PTR nIDEvent)
{
	if (nIDEvent == TIMER_DLG_AUTOPROBE) {
		StartAutoProbe();
		return;
	}
	if (nIDEvent == TIMER_DLG_METRICS) {
		UpdateLiveMetricsDisplay();
		if (m_mode == PanelMode::Info) {
			UpdateBandwidthEstimate();
		}
		return;
	}
	__super::OnTimer(nIDEvent);
}

void CStreamDlg::OnDestroy()
{
	KillTimer(TIMER_DLG_AUTOPROBE);
	KillTimer(TIMER_DLG_METRICS);
	m_closing.store(true);
	m_playPending = false;
	CancelAutoProbe();
	JoinAutoProbeThread();
	JoinProbeThread();
	StopWarmClient();
	RestoreActiveStreamBandwidth();
	__super::OnDestroy();
}
