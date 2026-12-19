#include "stdafx.h"
#include "StreamDlg.h"
#include "StreamLogger.h"
#include "UpdateChecker.h"
#include "MainFrm.h"
#include "resource.h"
#include "controls/DarkTheme.h"
#include "DSUtil/UrlParser.h"
#include <algorithm>
#include <cmath>
#include <cstdlib>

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

	CStringW FormatEpochMsLocal(ULONGLONG ms)
	{
		if (ms == 0) {
			return L"Unknown time";
		}
		const ULONGLONG fileTimeVal = ms * 10000ULL + 116444736000000000ULL;
		FILETIME ft = {};
		ft.dwLowDateTime = static_cast<DWORD>(fileTimeVal & 0xFFFFFFFFULL);
		ft.dwHighDateTime = static_cast<DWORD>(fileTimeVal >> 32);
		FILETIME localFt = {};
		SYSTEMTIME st = {};
		if (!::FileTimeToLocalFileTime(&ft, &localFt) || !::FileTimeToSystemTime(&localFt, &st)) {
			return L"Unknown time";
		}
		CStringW out;
		out.Format(L"%04u-%02u-%02u %02u:%02u:%02u", st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond);
		return out;
	}

	CStringW FormatQueueItemLabel(const ScannedStreamItem& item, bool isActive)
	{
		CStringW prefix = isActive ? L"[PLAYING] " : L"";
		CStringW src = item.source.IsEmpty() ? L"direct" : item.source;
		CStringW title = !item.title.IsEmpty() ? item.title : item.redactedUrl;
		CStringW meta;
		if (item.videoHeight > 0) {
			CStringW r;
			r.Format(L"%up", item.videoHeight);
			meta += r;
		}
		if (item.hasDuration && item.durationSeconds > 0.5) {
			if (!meta.IsEmpty()) {
				meta += L" ";
			}
			const ULONGLONG secs = static_cast<ULONGLONG>(item.durationSeconds + 0.5);
			CStringW d;
			if (secs >= 3600) {
				d.Format(L"%lluh%02llum", secs / 3600, (secs % 3600) / 60);
			} else {
				d.Format(L"%llum%02llus", secs / 60, secs % 60);
			}
			meta += d;
		}
		if (item.hasContentLength && item.contentLength > 0) {
			if (!meta.IsEmpty()) {
				meta += L" ";
			}
			meta += FormatShortSize(item.contentLength);
		}
		CStringW line;
		if (!meta.IsEmpty()) {
			line.Format(L"%s[%s] %s  (%s)", prefix.GetString(), src.GetString(), title.GetString(), meta.GetString());
		} else {
			line.Format(L"%s[%s] %s", prefix.GetString(), src.GetString(), title.GetString());
		}
		return line;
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

CStreamDlg::CStreamDlg(CMainFrame* pMainFrame, CWnd* pParent, PanelMode initialMode)
	: CResizableDialog(CStreamDlg::IDD, pParent)
	, m_pMainFrame(pMainFrame)
	, m_initialMode(initialMode)
{
	m_hIcon = static_cast<HICON>(LoadImageW(AfxGetInstanceHandle(), MAKEINTRESOURCEW(IDR_MAINFRAME), IMAGE_ICON, 0, 0, LR_DEFAULTSIZE));
}

CStreamDlg::~CStreamDlg()
{
	m_closing.store(true);
	CancelAutoProbe();
	CancelLinkScan();
	JoinAutoProbeThread();
	JoinScanThread();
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

void CStreamDlg::JoinScanThread()
{
	m_scanCancel.store(true);
	if (m_scanThread.joinable()) {
		m_scanThread.join();
	}
}

void CStreamDlg::CancelLinkScan()
{
	if (::IsWindow(m_hWnd)) {
		KillTimer(TIMER_DLG_AUTOSCAN);
	}
	m_scanCancel.store(true);
	m_scanning.store(false);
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
	DDX_Control(pDX, IDC_STREAM_THEME_COMBO, m_themeCombo);
	DDX_Control(pDX, IDC_STREAM_QUEUE_LIST, m_queueList);
	DDX_Control(pDX, IDC_STREAM_FAILED_LIST, m_failedList);
}

BEGIN_MESSAGE_MAP(CStreamDlg, CResizableDialog)
	ON_EN_CHANGE(IDC_STREAM_URL_EDIT, OnEnChangeUrl)
	ON_EN_CHANGE(IDC_STREAM_AUTH_EDIT, OnEnChangeHeaders)
	ON_EN_CHANGE(IDC_STREAM_HEADERS_EDIT, OnEnChangeHeaders)
	ON_BN_CLICKED(IDC_STREAM_TAB_URL, OnBnClickedTabUrl)
	ON_BN_CLICKED(IDC_STREAM_TAB_QUEUE, OnBnClickedTabQueue)
	ON_BN_CLICKED(IDC_STREAM_TAB_FAILED, OnBnClickedTabFailed)
	ON_BN_CLICKED(IDC_STREAM_TAB_INFO, OnBnClickedTabInfo)
	ON_BN_CLICKED(IDC_STREAM_TAB_ADV, OnBnClickedTabAdvanced)
	ON_BN_CLICKED(IDC_STREAM_TAB_HUD, OnBnClickedTabHud)
	ON_BN_CLICKED(IDC_STREAM_YTDLP_CHK, OnBnClickedYtDlpToggle)
	ON_BN_CLICKED(IDC_STREAM_SCAN_BTN, OnBnClickedScanLinks)
	ON_BN_CLICKED(IDC_STREAM_QUEUE_PLAY_BTN, OnBnClickedQueuePlaySelected)
	ON_BN_CLICKED(IDC_STREAM_QUEUE_REFRESH_BTN, OnBnClickedQueueRefresh)
	ON_LBN_DBLCLK(IDC_STREAM_QUEUE_LIST, OnLbnDblclkQueueList)
	ON_LBN_SELCHANGE(IDC_STREAM_FAILED_LIST, OnLbnSelchangeFailedList)
	ON_BN_CLICKED(IDC_STREAM_HUD_SHOW, OnBnClickedHudToggle)
	ON_BN_CLICKED(IDC_STREAM_HUD_DL, OnBnClickedHudToggle)
	ON_BN_CLICKED(IDC_STREAM_HUD_FWD, OnBnClickedHudToggle)
	ON_BN_CLICKED(IDC_STREAM_HUD_PING, OnBnClickedHudToggle)
	ON_BN_CLICKED(IDC_STREAM_HUD_UL, OnBnClickedHudToggle)
	ON_BN_CLICKED(IDC_STREAM_HUD_BUF, OnBnClickedHudToggle)
	ON_BN_CLICKED(IDC_STREAM_HUD_ALL, OnBnClickedHudSelectAll)
	ON_BN_CLICKED(IDC_STREAM_HUD_HIDE, OnBnClickedHudHideAll)
	ON_BN_CLICKED(IDC_STREAM_SEEK_KEYFRAME_CHK, OnBnClickedSeekKeyframeToggle)
	ON_BN_CLICKED(IDC_STREAM_SEEK_APPLY_BTN, OnBnClickedSeekApply)
	ON_CBN_SELCHANGE(IDC_STREAM_THEME_COMBO, OnCbnSelChangeTheme)
	ON_CBN_SELCHANGE(IDC_STREAM_HEADROOM_COMBO, OnCbnSelChangeEstimate)
	ON_BN_CLICKED(IDOK, OnBnClickedOk)
	ON_BN_CLICKED(IDC_STREAM_OPEN_FILE_BTN, OnBnClickedOpenFile)
	ON_BN_CLICKED(IDC_STREAM_CHECK_UPDATE_BTN, OnBnClickedCheckUpdates)
	ON_BN_CLICKED(IDC_STREAM_DUAL_SUB_BTN, OnBnClickedDualSub)
	ON_BN_CLICKED(IDC_STREAM_SUB_SEARCH_BTN, OnBnClickedSubSearch)
	ON_BN_CLICKED(IDC_STREAM_CAST_BTN, OnBnClickedCastDlna)
	ON_BN_CLICKED(IDC_STREAM_STOP_BTN, OnBnClickedStopStream)
	ON_BN_CLICKED(IDCANCEL, OnBnClickedCancel)
	ON_NOTIFY(NM_CLICK, IDC_STREAM_CREDIT_LINK, OnTelegramCodeEc)
	ON_NOTIFY(NM_RETURN, IDC_STREAM_CREDIT_LINK, OnTelegramCodeEc)
	ON_WM_TIMER()
	ON_WM_DESTROY()
	ON_MESSAGE(WM_STREAM_PROBE_DONE, OnStreamProbeDone)
	ON_MESSAGE(WM_STREAM_AUTOPROBE_DONE, OnStreamAutoProbeDone)
	ON_MESSAGE(WM_STREAM_SCAN_DONE, OnStreamScanDone)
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

	m_themeCombo.AddString(L"Default Black (Classic)");
	m_themeCombo.AddString(L"Pink Edition (#FF5CA8)");
	m_themeCombo.AddString(L"White (Light)");
	SyncThemeComboFromSettings();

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
	AddAnchor(IDC_STREAM_YTDLP_CHK, BOTTOM_LEFT);
	AddAnchor(IDC_STREAM_SCAN_BTN, BOTTOM_RIGHT);
	AddAnchor(IDC_STREAM_SECURITY_NOTE, BOTTOM_LEFT, BOTTOM_RIGHT);
	AddAnchor(IDC_STREAM_QUEUE_HDR, TOP_LEFT, TOP_RIGHT);
	AddAnchor(IDC_STREAM_QUEUE_LIST, TOP_LEFT, BOTTOM_RIGHT);
	AddAnchor(IDC_STREAM_QUEUE_PLAY_BTN, BOTTOM_LEFT);
	AddAnchor(IDC_STREAM_QUEUE_REFRESH_BTN, BOTTOM_LEFT);
	AddAnchor(IDC_STREAM_QUEUE_STATUS, BOTTOM_LEFT, BOTTOM_RIGHT);
	AddAnchor(IDC_STREAM_FAILED_HDR, TOP_LEFT, TOP_RIGHT);
	AddAnchor(IDC_STREAM_FAILED_LIST, TOP_LEFT, TOP_RIGHT);
	AddAnchor(IDC_STREAM_FAILED_DETAIL, TOP_LEFT, BOTTOM_RIGHT);
	AddAnchor(IDC_STREAM_FAILED_STATUS, BOTTOM_LEFT, BOTTOM_RIGHT);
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
	AddAnchor(IDC_STREAM_CHECK_UPDATE_BTN, BOTTOM_LEFT);
	AddAnchor(IDC_STREAM_DUAL_SUB_BTN, BOTTOM_LEFT);
	AddAnchor(IDC_STREAM_SUB_SEARCH_BTN, BOTTOM_LEFT);
	AddAnchor(IDC_STREAM_CAST_BTN, BOTTOM_LEFT);
	AddAnchor(IDOK, BOTTOM_RIGHT);
	AddAnchor(IDCANCEL, BOTTOM_RIGHT);

	CRect r;
	GetWindowRect(&r);
	SetMinTrackSize(r.Size());

	SyncYtDlpCheckbox();
	SyncHudControlsFromSettings();
	SyncSeekControlsFromSettings();
	RefreshQueueAndFailedUI();
	SetPanelMode(m_initialMode);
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

	if (m_pMainFrame && (!m_pMainFrame->GetScannedPlayable().empty() || !m_pMainFrame->GetScannedNotPlayable().empty())) {
		StartLinkScan(L"", L"", true, false);
	}

	DarkTheme::ThemeDialog(GetSafeHwnd());
	return TRUE;
}

void CStreamDlg::SetPanelMode(PanelMode mode)
{
	m_mode = mode;

	const int urlShow = (mode == PanelMode::Url) ? SW_SHOW : SW_HIDE;
	const int queueShow = (mode == PanelMode::Queue) ? SW_SHOW : SW_HIDE;
	const int failedShow = (mode == PanelMode::Failed) ? SW_SHOW : SW_HIDE;
	const int infoShow = (mode == PanelMode::Info) ? SW_SHOW : SW_HIDE;
	const int advShow = (mode == PanelMode::Advanced) ? SW_SHOW : SW_HIDE;
	const int hudShow = (mode == PanelMode::Hud) ? SW_SHOW : SW_HIDE;

	constexpr UINT urlControls[] = {
		IDC_STREAM_VALIDATION_TEXT,
		IDC_STREAM_STATUS_TEXT,
		IDC_STREAM_YTDLP_CHK,
		IDC_STREAM_SCAN_BTN,
		IDC_STREAM_SECURITY_NOTE
	};
	constexpr UINT queueControls[] = {
		IDC_STREAM_QUEUE_HDR,
		IDC_STREAM_QUEUE_LIST,
		IDC_STREAM_QUEUE_PLAY_BTN,
		IDC_STREAM_QUEUE_REFRESH_BTN,
		IDC_STREAM_QUEUE_STATUS
	};
	constexpr UINT failedControls[] = {
		IDC_STREAM_FAILED_HDR,
		IDC_STREAM_FAILED_LIST,
		IDC_STREAM_FAILED_DETAIL,
		IDC_STREAM_FAILED_STATUS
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
		IDC_STREAM_SEEK_HDR,
		IDC_STREAM_SEEK_SMALL_LBL,
		IDC_STREAM_SEEK_SMALL_EDIT,
		IDC_STREAM_SEEK_MED_LBL,
		IDC_STREAM_SEEK_MED_EDIT,
		IDC_STREAM_SEEK_LARGE_LBL,
		IDC_STREAM_SEEK_LARGE_EDIT,
		IDC_STREAM_SEEK_COALESCE_LBL,
		IDC_STREAM_SEEK_COALESCE_EDIT,
		IDC_STREAM_SEEK_KEYFRAME_CHK,
		IDC_STREAM_SEEK_APPLY_BTN,
		IDC_STREAM_THEME_LABEL,
		IDC_STREAM_THEME_COMBO,
		IDC_STREAM_HUD_NOTE
	};

	for (const UINT id : urlControls) {
		if (CWnd* pWnd = GetDlgItem(id)) {
			pWnd->ShowWindow(urlShow);
		}
	}
	for (const UINT id : queueControls) {
		if (CWnd* pWnd = GetDlgItem(id)) {
			pWnd->ShowWindow(queueShow);
		}
	}
	for (const UINT id : failedControls) {
		if (CWnd* pWnd = GetDlgItem(id)) {
			pWnd->ShowWindow(failedShow);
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
		} else if (mode == PanelMode::Queue) {
			pBox->SetWindowTextW(L"Playable Scanned Videos Queue");
		} else if (mode == PanelMode::Failed) {
			pBox->SetWindowTextW(L"Not Playable / Expired Links (Most Recent First)");
		} else if (mode == PanelMode::Info) {
			pBox->SetWindowTextW(L"Auto-Detected Playback Requirements");
		} else if (mode == PanelMode::Advanced) {
			pBox->SetWindowTextW(L"Advanced request headers (optional, memory-only)");
		} else {
			pBox->SetWindowTextW(L"Top-Right Bar HUD & Customizable Seek");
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
	const bool ytDlpOn = AfxGetAppSettings().bYdlEnable;
	const CStringW ytDlpPath = AfxGetAppSettings().strYdlExePath;
	m_autoProbeThread = std::thread([this, hDlg, seq, key, rawUrl, auth, extra, halfRateBps, ytDlpOn, ytDlpPath]() {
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
			halfRateBps,
			ytDlpOn,
			ytDlpPath);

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
	CStringW raw;
	m_urlEdit.GetWindowTextW(raw);
	const int urlCount = CStreamClient::CountLikelyHttpUrls(raw);
	if (urlCount >= 2) {
		m_urlValid = false;
		if (CWnd* pPlay = GetDlgItem(IDOK)) {
			pPlay->EnableWindow(FALSE);
		}
		CancelAutoProbe();
		StopWarmClient();
		RestoreActiveStreamBandwidth();
		CStringW msg;
		msg.Format(L"Detected %d links in pasted text - auto-scanning playable videos...", urlCount);
		if (CWnd* pVal = GetDlgItem(IDC_STREAM_VALIDATION_TEXT)) {
			pVal->SetWindowTextW(msg);
		}
		KillTimer(TIMER_DLG_AUTOSCAN);
		SetTimer(TIMER_DLG_AUTOSCAN, 350, nullptr);
		return;
	}
	KillTimer(TIMER_DLG_AUTOSCAN);
	UpdateUrlValidation();
	ScheduleAutoProbe();
}

void CStreamDlg::SyncYtDlpCheckbox()
{
	if (auto* pBtn = static_cast<CButton*>(GetDlgItem(IDC_STREAM_YTDLP_CHK))) {
		pBtn->SetCheck(AfxGetAppSettings().bYdlEnable ? BST_CHECKED : BST_UNCHECKED);
	}
}

void CStreamDlg::OnBnClickedYtDlpToggle()
{
	CAppSettings& s = AfxGetAppSettings();
	if (auto* pBtn = static_cast<CButton*>(GetDlgItem(IDC_STREAM_YTDLP_CHK))) {
		s.bYdlEnable = (pBtn->GetCheck() == BST_CHECKED);
	}
	CStringW logMsg;
	logMsg.Format(L"yt-dlp toggled enabled=%d", s.bYdlEnable ? 1 : 0);
	StreamLogger::LogAction(L"dialog", logMsg);
	if (m_urlValid) {
		ScheduleAutoProbe();
	}
}

void CStreamDlg::OnBnClickedTabQueue()
{
	RefreshQueueAndFailedUI();
	SetPanelMode(PanelMode::Queue);
}

void CStreamDlg::OnBnClickedTabFailed()
{
	RefreshQueueAndFailedUI();
	SetPanelMode(PanelMode::Failed);
}

void CStreamDlg::OnBnClickedScanLinks()
{
	CStringW raw;
	m_urlEdit.GetWindowTextW(raw);
	raw.Trim();
	if (raw.IsEmpty()) {
		if (CWnd* pStatus = GetDlgItem(IDC_STREAM_STATUS_TEXT)) {
			pStatus->SetWindowTextW(L"Paste one or more http:// or https:// links above, or click Browse File... to load a .txt link file.");
		}
		return;
	}
	StartLinkScan(raw, L"", false, true);
}

void CStreamDlg::OnBnClickedQueuePlaySelected()
{
	if (!m_pMainFrame) {
		return;
	}
	const int sel = m_queueList.GetCurSel();
	if (sel == LB_ERR) {
		return;
	}
	if (m_pMainFrame->PlayScannedStreamAt(sel)) {
		OnOK();
	}
}

void CStreamDlg::OnBnClickedQueueRefresh()
{
	StartLinkScan(L"", L"", true, false);
}

void CStreamDlg::OnLbnDblclkQueueList()
{
	OnBnClickedQueuePlaySelected();
}

void CStreamDlg::OnLbnSelchangeFailedList()
{
	UpdateFailedDetailSelection();
}

void CStreamDlg::StartLinkScan(const CStringW& text, const CStringW& filePath, bool isRefresh, bool switchToQueue)
{
	if (m_closing.load()) {
		return;
	}
	KillTimer(TIMER_DLG_AUTOSCAN);
	JoinScanThread();
	m_scanCancel.store(false);
	m_scanning.store(true);
	const ULONGLONG seq = ++m_scanSeq;

	std::vector<ScanLinkInput> prevEntries;
	if (isRefresh && m_pMainFrame) {
		for (const auto& item : m_pMainFrame->GetScannedPlayable()) {
			ScanLinkInput in;
			in.url = item.url;
			in.wasPlayable = true;
			prevEntries.push_back(std::move(in));
		}
		for (const auto& item : m_pMainFrame->GetScannedNotPlayable()) {
			ScanLinkInput in;
			in.url = item.url;
			in.wasPlayable = false;
			in.hasExpiredAt = item.hasExpiredAt;
			in.expiredAtMs = item.expiredAtMs;
			prevEntries.push_back(std::move(in));
		}
		if (prevEntries.empty()) {
			m_scanning.store(false);
			return;
		}
	}

	const bool ytDlpOn = AfxGetAppSettings().bYdlEnable;
	const CStringW ytDlpPath = AfxGetAppSettings().strYdlExePath;
	if (CWnd* pQStatus = GetDlgItem(IDC_STREAM_QUEUE_STATUS)) {
		pQStatus->SetWindowTextW(isRefresh ? L"Refreshing all scanned links..." : L"Scanning links in parallel...");
	}
	if (CWnd* pStatus = GetDlgItem(IDC_STREAM_STATUS_TEXT)) {
		pStatus->SetWindowTextW(isRefresh ? L"Refreshing existing scanned links..." : L"Extracting and verifying video links via Rust engine...");
	}

	const HWND hDlg = GetSafeHwnd();
	m_scanThread = std::thread([this, hDlg, seq, text, filePath, prevEntries, ytDlpOn, ytDlpPath, isRefresh, switchToQueue]() {
		auto msg = std::make_unique<ScanResultMsg>();
		msg->seq = seq;
		msg->isRefresh = isRefresh;
		msg->switchToQueue = switchToQueue;
		msg->success = CStreamClient::ScanLinks(
			text,
			filePath,
			prevEntries,
			ytDlpOn,
			ytDlpPath,
			msg->report,
			msg->error,
			&m_scanCancel);
		if (!m_closing.load() && ::IsWindow(hDlg)) {
			::PostMessageW(hDlg, WM_STREAM_SCAN_DONE, 0, reinterpret_cast<LPARAM>(msg.release()));
		}
	});
}

LRESULT CStreamDlg::OnStreamScanDone(WPARAM, LPARAM lParam)
{
	std::unique_ptr<ScanResultMsg> msg(reinterpret_cast<ScanResultMsg*>(lParam));
	if (m_scanThread.joinable()) {
		m_scanThread.join();
	}
	m_scanning.store(false);
	if (!msg || m_closing.load() || msg->seq != m_scanSeq) {
		return 0;
	}
	if (!msg->success) {
		CStringW errTxt;
		errTxt.Format(L"Scan error: %s", msg->error.GetString());
		if (CWnd* pQStatus = GetDlgItem(IDC_STREAM_QUEUE_STATUS)) {
			pQStatus->SetWindowTextW(errTxt);
		}
		if (CWnd* pStatus = GetDlgItem(IDC_STREAM_STATUS_TEXT)) {
			pStatus->SetWindowTextW(errTxt);
		}
		return 0;
	}
	if (m_pMainFrame) {
		m_pMainFrame->SetScannedStreamResults(msg->report, -1);
	}
	RefreshQueueAndFailedUI();
	if (msg->switchToQueue) {
		SetPanelMode(msg->report.playable.empty() && !msg->report.notPlayable.empty() ? PanelMode::Failed : PanelMode::Queue);
	}
	UpdateStatusSummary();
	return 0;
}

void CStreamDlg::RefreshQueueAndFailedUI()
{
	if (!m_pMainFrame) {
		return;
	}
	const auto& playable = m_pMainFrame->GetScannedPlayable();
	const auto& failed = m_pMainFrame->GetScannedNotPlayable();
	const int activeIdx = m_pMainFrame->GetActiveScannedIndex();

	CStringW qTab, fTab;
	qTab.Format(L"Queue (%zu)", playable.size());
	fTab.Format(L"Not Playable (%zu)", failed.size());
	if (CWnd* pQTab = GetDlgItem(IDC_STREAM_TAB_QUEUE)) {
		pQTab->SetWindowTextW(qTab);
	}
	if (CWnd* pFTab = GetDlgItem(IDC_STREAM_TAB_FAILED)) {
		pFTab->SetWindowTextW(fTab);
	}

	if (::IsWindow(m_queueList.m_hWnd)) {
		m_queueList.ResetContent();
		for (size_t i = 0; i < playable.size(); ++i) {
			m_queueList.AddString(FormatQueueItemLabel(playable[i], static_cast<int>(i) == activeIdx));
		}
		if (!playable.empty()) {
			m_queueList.SetCurSel(activeIdx >= 0 && activeIdx < static_cast<int>(playable.size()) ? activeIdx : 0);
		}
	}

	if (::IsWindow(m_failedList.m_hWnd)) {
		m_failedList.ResetContent();
		for (const auto& item : failed) {
			const ULONGLONG ts = item.hasExpiredAt ? item.expiredAtMs : item.checkedAtMs;
			CStringW line;
			line.Format(L"[%s] %s  -  %s", FormatEpochMsLocal(ts).GetString(), item.title.GetString(), item.error.GetString());
			m_failedList.AddString(line);
		}
		if (!failed.empty()) {
			m_failedList.SetCurSel(0);
		}
	}
	UpdateFailedDetailSelection();

	if (CWnd* pQStatus = GetDlgItem(IDC_STREAM_QUEUE_STATUS)) {
		CStringW status;
		if (m_pMainFrame->GetScannedTruncated() > 0) {
			status.Format(L"%zu playable | %zu failed (+%d capped at 50) | yt-dlp: %s",
				playable.size(), failed.size(), m_pMainFrame->GetScannedTruncated(),
				m_pMainFrame->GetScannedYtDlpAvailable() ? L"ready" : L"missing");
		} else {
			status.Format(L"%zu playable | %zu failed | yt-dlp: %s",
				playable.size(), failed.size(),
				m_pMainFrame->GetScannedYtDlpAvailable() ? L"ready" : L"missing");
		}
		pQStatus->SetWindowTextW(status);
	}
}

void CStreamDlg::UpdateFailedDetailSelection()
{
	CWnd* pDetail = GetDlgItem(IDC_STREAM_FAILED_DETAIL);
	if (!pDetail || !m_pMainFrame) {
		return;
	}
	const auto& failed = m_pMainFrame->GetScannedNotPlayable();
	const int sel = ::IsWindow(m_failedList.m_hWnd) ? m_failedList.GetCurSel() : LB_ERR;
	if (sel == LB_ERR || sel >= static_cast<int>(failed.size())) {
		pDetail->SetWindowTextW(failed.empty() ? L"No failed or expired links." : L"Select an item above to inspect its error.");
		return;
	}
	const auto& item = failed[sel];
	const ULONGLONG ts = item.hasExpiredAt ? item.expiredAtMs : item.checkedAtMs;
	CStringW detail;
	detail.Format(L"URL: %s\r\nSource: %s | Expired/Checked: %s\r\nError: %s",
		item.redactedUrl.GetString(),
		item.source.GetString(),
		FormatEpochMsLocal(ts).GetString(),
		item.error.GetString());
	pDetail->SetWindowTextW(detail);
}

bool CStreamDlg::IsAllowedVideoOrAudioExt(const CStringW& filePath) const
{
	const int dot = filePath.ReverseFind(L'.');
	if (dot < 0) {
		return false;
	}
	CStringW ext = filePath.Mid(dot + 1);
	ext.MakeLower();
	constexpr LPCWSTR kAllowed[] = {
		L"mkv", L"mp4", L"avi", L"mov", L"wmv", L"flv", L"webm", L"ts", L"m2ts", L"mts",
		L"mpg", L"mpeg", L"m4v", L"vob", L"ogv", L"3gp", L"3g2", L"rmvb", L"divx", L"asf",
		L"f4v", L"mp3", L"flac", L"wav", L"aac", L"m4a", L"opus", L"ogg"
	};
	for (LPCWSTR a : kAllowed) {
		if (ext == a) {
			return true;
		}
	}
	return false;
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
	SyncSeekControlsFromSettings();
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

void CStreamDlg::SyncSeekControlsFromSettings()
{
	const CAppSettings& s = AfxGetAppSettings();
	auto formatSecs = [](int ms) -> CStringW {
		CStringW out;
		const double secs = static_cast<double>(std::max(ms, 100)) / 1000.0;
		if (std::fabs(secs - std::round(secs)) < 0.001) {
			out.Format(L"%.0f", secs);
		} else {
			out.Format(L"%.1f", secs);
		}
		return out;
	};
	SetDlgItemTextW(IDC_STREAM_SEEK_SMALL_EDIT, formatSecs(s.nJumpDistS));
	SetDlgItemTextW(IDC_STREAM_SEEK_MED_EDIT, formatSecs(s.nJumpDistM));
	SetDlgItemTextW(IDC_STREAM_SEEK_LARGE_EDIT, formatSecs(s.nJumpDistL));
	CStringW delayStr;
	delayStr.Format(L"%d", std::clamp(s.nStreamSeekCoalesceMs, 0, 500));
	SetDlgItemTextW(IDC_STREAM_SEEK_COALESCE_EDIT, delayStr);
	if (auto* pBtn = static_cast<CButton*>(GetDlgItem(IDC_STREAM_SEEK_KEYFRAME_CHK))) {
		pBtn->SetCheck(s.fFastSeek ? BST_CHECKED : BST_UNCHECKED);
	}
}

void CStreamDlg::ApplySeekSettingsFromControls()
{
	CAppSettings& s = AfxGetAppSettings();
	auto parseSecsToMs = [this](UINT id, int fallbackMs) -> int {
		CStringW txt;
		GetDlgItemTextW(id, txt);
		txt.Trim();
		if (txt.IsEmpty()) {
			return fallbackMs;
		}
		wchar_t* endPtr = nullptr;
		const double val = std::wcstod(txt.GetString(), &endPtr);
		if (endPtr == txt.GetString() || !std::isfinite(val)) {
			return fallbackMs;
		}
		const double clamped = std::clamp(val, 0.1, 3600.0);
		return static_cast<int>(std::llround(clamped * 1000.0));
	};
	s.nJumpDistS = parseSecsToMs(IDC_STREAM_SEEK_SMALL_EDIT, s.nJumpDistS);
	s.nJumpDistM = parseSecsToMs(IDC_STREAM_SEEK_MED_EDIT, s.nJumpDistM);
	s.nJumpDistL = parseSecsToMs(IDC_STREAM_SEEK_LARGE_EDIT, s.nJumpDistL);
	CStringW delayTxt;
	GetDlgItemTextW(IDC_STREAM_SEEK_COALESCE_EDIT, delayTxt);
	delayTxt.Trim();
	if (!delayTxt.IsEmpty()) {
		const int delayMs = _wtoi(delayTxt.GetString());
		s.nStreamSeekCoalesceMs = std::clamp(delayMs, 0, 500);
	}
	if (auto* pBtn = static_cast<CButton*>(GetDlgItem(IDC_STREAM_SEEK_KEYFRAME_CHK))) {
		s.fFastSeek = (pBtn->GetCheck() == BST_CHECKED);
	}
	SyncSeekControlsFromSettings();
	CStringW logMsg;
	logMsg.Format(L"seek_settings small_ms=%d med_ms=%d large_ms=%d coalesce_ms=%d fast_seek=%d",
		s.nJumpDistS, s.nJumpDistM, s.nJumpDistL, s.nStreamSeekCoalesceMs, s.fFastSeek ? 1 : 0);
	StreamLogger::LogAction(L"dialog", logMsg);
}

void CStreamDlg::OnBnClickedTabHud()
{
	SyncHudControlsFromSettings();
	SyncSeekControlsFromSettings();
	SetPanelMode(PanelMode::Hud);
}

void CStreamDlg::OnBnClickedHudToggle()
{
	ApplyHudCheckboxesToSettings();
}

void CStreamDlg::OnBnClickedSeekKeyframeToggle()
{
	CAppSettings& s = AfxGetAppSettings();
	if (auto* pBtn = static_cast<CButton*>(GetDlgItem(IDC_STREAM_SEEK_KEYFRAME_CHK))) {
		s.fFastSeek = (pBtn->GetCheck() == BST_CHECKED);
	}
}

void CStreamDlg::OnBnClickedSeekApply()
{
	ApplySeekSettingsFromControls();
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

	const bool ytDlpOn = AfxGetAppSettings().bYdlEnable;
	const CStringW ytDlpPath = AfxGetAppSettings().strYdlExePath;
	m_probeThread = std::thread([this, hDlg, urlCopy, authCopy, hdrsCopy, halfRateBps, ytDlpOn, ytDlpPath]() {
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
			halfRateBps,
			ytDlpOn,
			ytDlpPath);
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
	StreamLogger::LogAction(L"dialog", L"Browse File clicked");
	constexpr LPCWSTR kFilter =
		L"Video & Link Files (*.mkv;*.mp4;*.avi;*.mov;*.webm;*.ts;*.m2ts;*.wmv;*.flv;*.m4v;*.mpg;*.mpeg;*.mp3;*.flac;*.wav;*.txt)|"
		L"*.mkv;*.mp4;*.avi;*.mov;*.webm;*.ts;*.m2ts;*.wmv;*.flv;*.m4v;*.mpg;*.mpeg;*.mp3;*.flac;*.wav;*.m4a;*.aac;*.opus;*.ogg;*.txt|"
		L"Link List Text Files (*.txt)|*.txt|"
		L"Video Files (*.mkv;*.mp4;*.avi;*.mov;*.webm;*.ts;*.m2ts;*.wmv;*.flv;*.m4v;*.mpg;*.mpeg)|"
		L"*.mkv;*.mp4;*.avi;*.mov;*.webm;*.ts;*.m2ts;*.wmv;*.flv;*.m4v;*.mpg;*.mpeg||";
	CFileDialog dlg(TRUE, nullptr, nullptr, OFN_FILEMUSTEXIST | OFN_HIDEREADONLY | OFN_PATHMUSTEXIST, kFilter, this);
	if (dlg.DoModal() != IDOK) {
		return;
	}
	const CStringW path = dlg.GetPathName();
	const int dot = path.ReverseFind(L'.');
	CStringW ext = (dot >= 0) ? path.Mid(dot + 1) : CStringW();
	ext.MakeLower();

	if (ext == L"txt") {
		StartLinkScan(L"", path, false, true);
		return;
	}
	if (!IsAllowedVideoOrAudioExt(path)) {
		AfxMessageBox(L"Only supported video/audio files and .txt link lists (<= 2 MB) are allowed. Archives (.zip, .rar, .7z) and executables are blocked.", MB_ICONWARNING | MB_OK);
		return;
	}
	m_closing.store(true);
	m_playPending = false;
	CancelAutoProbe();
	CancelLinkScan();
	JoinAutoProbeThread();
	JoinScanThread();
	JoinProbeThread();
	StopWarmClient();
	RestoreActiveStreamBandwidth();
	if (m_pMainFrame && ::IsWindow(m_pMainFrame->m_hWnd)) {
		m_pMainFrame->OpenLocalMediaFile(path);
	}
	OnOK();
}

void CStreamDlg::OnBnClickedCancel()
{
	StreamLogger::LogAction(L"dialog", L"Cancel clicked");
	m_closing.store(true);
	m_playPending = false;
	CancelAutoProbe();
	CancelLinkScan();
	if (CWnd* pStatus = GetDlgItem(IDC_STREAM_STATUS_TEXT)) {
		pStatus->SetWindowTextW(L"Cancelling...");
	}
	JoinAutoProbeThread();
	JoinScanThread();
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
	if (nIDEvent == TIMER_DLG_AUTOSCAN) {
		KillTimer(TIMER_DLG_AUTOSCAN);
		CStringW raw;
		m_urlEdit.GetWindowTextW(raw);
		if (CStreamClient::CountLikelyHttpUrls(raw) >= 2) {
			StartLinkScan(raw, L"", false, true);
		}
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
	KillTimer(TIMER_DLG_AUTOSCAN);
	KillTimer(TIMER_DLG_METRICS);
	m_closing.store(true);
	m_playPending = false;
	CancelAutoProbe();
	CancelLinkScan();
	JoinAutoProbeThread();
	JoinScanThread();
	JoinProbeThread();
	StopWarmClient();
	RestoreActiveStreamBandwidth();
	__super::OnDestroy();
}

namespace
{
	CStringA EscapeJsonUtf8(const CStringW& input)
	{
		const CStringA utf8 = WStrToUTF8(input);
		CStringA out;
		for (int i = 0; i < utf8.GetLength(); ++i) {
			const unsigned char c = static_cast<unsigned char>(utf8[i]);
			switch (c) {
				case '\\': out += "\\\\"; break;
				case '"':  out += "\\\""; break;
				case '\n': out += "\\n"; break;
				case '\r': out += "\\r"; break;
				case '\t': out += "\\t"; break;
				default:
					if (c >= 0x20) {
						out += static_cast<char>(c);
					}
					break;
			}
		}
		return out;
	}

	CStringW ResolvePeHelperExe()
	{
		wchar_t modPath[MAX_PATH] = {};
		if (::GetModuleFileNameW(nullptr, modPath, MAX_PATH) == 0) {
			return L"stream-core.exe";
		}
		CStringW dir(modPath);
		const int slash = dir.ReverseFind(L'\\');
		if (slash >= 0) {
			dir = dir.Left(slash + 1);
		}
		const CStringW beside = dir + L"stream-core.exe";
		if (::GetFileAttributesW(beside) != INVALID_FILE_ATTRIBUTES) {
			return beside;
		}
		return L"stream-core.exe";
	}

	bool RunPeHelperJson(const CStringA& reqJson, CStringA& outResp, DWORD timeoutMs)
	{
		outResp.Empty();
		SECURITY_ATTRIBUTES sa = {};
		sa.nLength = sizeof(sa);
		sa.bInheritHandle = TRUE;

		HANDLE inRead = nullptr, inWrite = nullptr;
		HANDLE outRead = nullptr, outWrite = nullptr;
		if (!::CreatePipe(&inRead, &inWrite, &sa, 0)) {
			return false;
		}
		if (!::CreatePipe(&outRead, &outWrite, &sa, 0)) {
			::CloseHandle(inRead);
			::CloseHandle(inWrite);
			return false;
		}
		::SetHandleInformation(inWrite, HANDLE_FLAG_INHERIT, 0);
		::SetHandleInformation(outRead, HANDLE_FLAG_INHERIT, 0);

		const CStringW exe = ResolvePeHelperExe();
		CStringW cmd;
		cmd.Format(L"\"%s\"", exe.GetString());
		std::vector<wchar_t> cmdBuf(cmd.GetLength() + 1);
		wcscpy_s(cmdBuf.data(), cmdBuf.size(), cmd.GetString());

		STARTUPINFOW si = {};
		si.cb = sizeof(si);
		si.dwFlags = STARTF_USESTDHANDLES | STARTF_USESHOWWINDOW;
		si.wShowWindow = SW_HIDE;
		si.hStdInput = inRead;
		si.hStdOutput = outWrite;
		si.hStdError = outWrite;

		PROCESS_INFORMATION pi = {};
		const BOOL ok = ::CreateProcessW(
			exe.GetString(),
			cmdBuf.data(),
			nullptr,
			nullptr,
			TRUE,
			CREATE_NO_WINDOW,
			nullptr,
			nullptr,
			&si,
			&pi);
		::CloseHandle(inRead);
		::CloseHandle(outWrite);
		if (!ok) {
			::CloseHandle(inWrite);
			::CloseHandle(outRead);
			return false;
		}

		CStringA line = reqJson + "\n";
		DWORD written = 0;
		::WriteFile(inWrite, line.GetString(), static_cast<DWORD>(line.GetLength()), &written, nullptr);
		::CloseHandle(inWrite);

		const ULONGLONG deadline = ::GetTickCount64() + timeoutMs;
		char buf[4096];
		while (::GetTickCount64() < deadline) {
			DWORD avail = 0;
			if (!::PeekNamedPipe(outRead, nullptr, 0, nullptr, &avail, nullptr)) {
				break;
			}
			if (avail > 0) {
				DWORD got = 0;
				const DWORD toRead = (avail < sizeof(buf)) ? avail : static_cast<DWORD>(sizeof(buf));
				if (::ReadFile(outRead, buf, toRead, &got, nullptr) && got > 0) {
					if (outResp.GetLength() + static_cast<int>(got) <= 1024 * 1024) {
						outResp.Append(buf, static_cast<int>(got));
					}
					if (outResp.Find('\n') >= 0) {
						break;
					}
				} else {
					break;
				}
			} else {
				const DWORD waitRes = ::WaitForSingleObject(pi.hProcess, 40);
				if (waitRes == WAIT_OBJECT_0) {
					DWORD rem = 0;
					if (::PeekNamedPipe(outRead, nullptr, 0, nullptr, &rem, nullptr) && rem > 0) {
						continue;
					}
					break;
				}
			}
		}

		if (::WaitForSingleObject(pi.hProcess, 200) == WAIT_TIMEOUT) {
			::TerminateProcess(pi.hProcess, 1);
		}
		::CloseHandle(pi.hThread);
		::CloseHandle(pi.hProcess);
		::CloseHandle(outRead);
		return !outResp.IsEmpty();
	}
}

void CStreamDlg::OnBnClickedCheckUpdates()
{
	StreamLogger::LogAction(L"dialog", L"clicked Updates button");
	UpdateChecker::CheckForUpdate(false);
}

void CStreamDlg::OnBnClickedDualSub()
{
	constexpr LPCWSTR kSubFilter = L"Subtitles (*.srt;*.vtt;*.ass;*.ssa)|*.srt;*.vtt;*.ass;*.ssa|All Files (*.*)|*.*||";
	CFileDialog dlg1(TRUE, nullptr, nullptr, OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY, kSubFilter, this);
	dlg1.m_ofn.lpstrTitle = L"Select Primary Subtitle (Bottom - White)";
	if (dlg1.DoModal() != IDOK) {
		return;
	}
	CFileDialog dlg2(TRUE, nullptr, nullptr, OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY, kSubFilter, this);
	dlg2.m_ofn.lpstrTitle = L"Select Secondary Subtitle (Top - Pink)";
	if (dlg2.DoModal() != IDOK) {
		return;
	}
	CFileDialog dlgOut(FALSE, L"ass", L"dual_subtitles.ass", OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST, L"ASS Subtitle (*.ass)|*.ass||", this);
	dlgOut.m_ofn.lpstrTitle = L"Save Merged Dual-Language ASS Subtitle";
	if (dlgOut.DoModal() != IDOK) {
		return;
	}

	CStringA req;
	req.Format(
		"{\"mode\":\"sub_merge_dual\",\"primary_sub_path\":\"%s\",\"secondary_sub_path\":\"%s\",\"output_sub_path\":\"%s\",\"play_res_x\":1920,\"play_res_y\":1080}",
		EscapeJsonUtf8(dlg1.GetPathName()).GetString(),
		EscapeJsonUtf8(dlg2.GetPathName()).GetString(),
		EscapeJsonUtf8(dlgOut.GetPathName()).GetString());

	CWaitCursor wait;
	CStringA resp;
	if (!RunPeHelperJson(req, resp, 10000) || resp.Find("\"ok\":true") < 0) {
		AfxMessageBox(L"Failed to merge dual subtitles. Make sure both files are valid SRT/VTT/ASS/SSA subtitles (<= 16 MB each).", MB_OK | MB_ICONERROR);
		return;
	}
	CStringW msg;
	msg.Format(
		L"Dual-language ASS subtitle created!\n\nPrimary (bottom white) + Secondary (top pink #FF80BE)\nSaved to:\n%s\n\nLoad it via File -> Subtitle -> Load Subtitle (or drag & drop onto the video).",
		dlgOut.GetPathName().GetString());
	AfxMessageBox(msg, MB_OK | MB_ICONINFORMATION);
}

void CStreamDlg::OnBnClickedCastDlna()
{
	CWaitCursor wait;
	CStringA resp;
	if (!RunPeHelperJson("{\"mode\":\"cast_discover\",\"cast_timeout_ms\":1500}", resp, 6000)) {
		AfxMessageBox(L"Could not launch DLNA discovery helper (stream-core.exe).", MB_OK | MB_ICONERROR);
		return;
	}
	if (resp.Find("\"location\"") < 0) {
		AfxMessageBox(
			L"No UPnP / DLNA Smart TVs or renderers responded on your local Wi-Fi/LAN within 1.5s.\n\n"
			L"Note: Encrypted proprietary AirPlay 2 and Google Cast v2 protocols require Apple/Google device auth and are not supported yet.",
			MB_OK | MB_ICONINFORMATION);
		return;
	}
	CStringW found;
	CStringW firstLocation;
	int pos = 0;
	int count = 0;
	while ((pos = resp.Find("\"location\":\"", pos)) >= 0 && count < 8) {
		pos += 12;
		const int end = resp.Find('"', pos);
		if (end <= pos) {
			break;
		}
		const CStringW loc = UTF8ToWStr(resp.Mid(pos, end - pos));
		if (firstLocation.IsEmpty()) {
			firstLocation = loc;
		}
		CStringW line;
		line.Format(L"%d. %s\n", ++count, loc.GetString());
		found += line;
		pos = end + 1;
	}

	CStringW activeUrl;
	m_urlEdit.GetWindowTextW(activeUrl);
	activeUrl.Trim();
	if (!firstLocation.IsEmpty() && (activeUrl.Left(7).CompareNoCase(L"http://") == 0 || activeUrl.Left(8).CompareNoCase(L"https://") == 0)) {
		CStringW ask;
		ask.Format(L"Discovered %d DLNA device(s):\n\n%s\nPush your current HTTP/HTTPS stream URL to TV #1 now?", count, found.GetString());
		if (AfxMessageBox(ask, MB_YESNO | MB_ICONQUESTION) == IDYES) {
			CStringA castReq;
			castReq.Format(
				"{\"mode\":\"cast_play\",\"allow_local_targets\":true,\"cast_control_url\":\"%s\",\"url\":\"%s\",\"cast_title\":\"MPC-PE Stream\"}",
				EscapeJsonUtf8(firstLocation).GetString(),
				EscapeJsonUtf8(activeUrl).GetString());
			CStringA castResp;
			if (RunPeHelperJson(castReq, castResp, 8000) && castResp.Find("\"ok\":true") >= 0) {
				AfxMessageBox(L"Sent stream to DLNA TV via AVTransport:1!", MB_OK | MB_ICONINFORMATION);
			} else {
				AfxMessageBox(L"TV did not accept AVTransport:1 Play (it may be a MediaServer or require a different endpoint).", MB_OK | MB_ICONWARNING);
			}
			return;
		}
	}

	CStringW msg;
	msg.Format(L"Discovered %d UPnP / DLNA device(s) on your LAN:\n\n%s", count, found.GetString());
	AfxMessageBox(msg, MB_OK | MB_ICONINFORMATION);
}

void CStreamDlg::SyncThemeComboFromSettings()
{
	if (::IsWindow(m_themeCombo.m_hWnd)) {
		const int mode = std::clamp(AfxGetAppSettings().nPeThemeMode, 0, 2);
		m_themeCombo.SetCurSel(mode);
	}
}

void CStreamDlg::ApplyPeThemePreset(int mode)
{
	CAppSettings& s = AfxGetAppSettings();
	s.nPeThemeMode = std::clamp(mode, 0, 2);
	if (s.nPeThemeMode == 0) {
		s.bUseDarkTheme = true;
		s.bDarkDialogs = true;
		s.bDarkMenu = true;
		s.bDarkTitle = true;
		s.nThemeBrightness = 15;
		s.nThemeRed = 255;
		s.nThemeGreen = 255;
		s.nThemeBlue = 255;
	} else if (s.nPeThemeMode == 1) {
		s.bUseDarkTheme = true;
		s.bDarkDialogs = true;
		s.bDarkMenu = true;
		s.bDarkTitle = true;
		s.nThemeBrightness = 20;
		s.nThemeRed = 255;
		s.nThemeGreen = 128;
		s.nThemeBlue = 192;
	} else {
		s.bUseDarkTheme = false;
		s.bDarkDialogs = false;
		s.bDarkMenu = false;
		s.bDarkTitle = false;
	}

	if (m_pMainFrame && ::IsWindow(m_pMainFrame->m_hWnd)) {
		m_pMainFrame->SetColor();
		m_pMainFrame->SetColorTitle();
		m_pMainFrame->SetColorMenu();
		m_pMainFrame->FlyBarSetPos();
		m_pMainFrame->Invalidate();
	}
	DarkTheme::RefreshTheme(GetSafeHwnd());
	Invalidate();
}

void CStreamDlg::OnCbnSelChangeTheme()
{
	const int sel = m_themeCombo.GetCurSel();
	if (sel >= 0 && sel <= 2) {
		ApplyPeThemePreset(sel);
	}
}

void CStreamDlg::OnBnClickedSubSearch()
{
	CStringW query;
	m_urlEdit.GetWindowTextW(query);
	query.Trim();
	if (query.IsEmpty()) {
		AfxMessageBox(
			L"Type a movie/show name in the URL box first, then click Sub Web.\n\n"
			L"Note: Set environment variable OPENSUBTITLES_API_KEY (free key from opensubtitles.com).",
			MB_OK | MB_ICONINFORMATION);
		return;
	}
	CStringA req;
	req.Format(
		"{\"mode\":\"sub_search\",\"sub_query\":\"%s\",\"sub_lang\":\"en\"}",
		EscapeJsonUtf8(query).GetString());
	CWaitCursor wait;
	CStringA resp;
	if (!RunPeHelperJson(req, resp, 10000) || resp.Find("\"ok\":true") < 0) {
		AfxMessageBox(
			L"Online subtitle search requires a free OpenSubtitles API key in environment variable OPENSUBTITLES_API_KEY (or internet access).\n\n"
			L"For offline dual subtitles, use the Dual Subs button next to it.",
			MB_OK | MB_ICONINFORMATION);
		return;
	}
	CStringW list;
	int pos = 0;
	int count = 0;
	while ((pos = resp.Find("\"release\":\"", pos)) >= 0 && count < 10) {
		pos += 11;
		const int end = resp.Find('"', pos);
		if (end <= pos) {
			break;
		}
		CStringW line;
		line.Format(L"%d. %s\n", ++count, UTF8ToWStr(resp.Mid(pos, end - pos)).GetString());
		list += line;
		pos = end + 1;
	}
	if (count == 0) {
		AfxMessageBox(L"No subtitles found for that query.", MB_OK | MB_ICONINFORMATION);
		return;
	}
	CStringW msg;
	msg.Format(L"Top %d English subtitle result(s) from OpenSubtitles:\n\n%s", count, list.GetString());
	AfxMessageBox(msg, MB_OK | MB_ICONINFORMATION);
}
