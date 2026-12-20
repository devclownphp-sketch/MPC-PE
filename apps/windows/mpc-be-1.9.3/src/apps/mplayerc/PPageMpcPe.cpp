#include "stdafx.h"
#include "MainFrm.h"
#include "PPageMpcPe.h"
#include "PPageSheet.h"
#include "UpdateChecker.h"

namespace {
	CStringW FormatSeekSeconds(int ms)
	{
		const double secs = std::clamp(static_cast<double>(ms) / 1000.0, 0.1, 3600.0);
		CStringW out;
		if (std::fabs(secs - std::round(secs)) < 0.05) {
			out.Format(L"%.0f", std::round(secs));
		} else {
			out.Format(L"%.1f", secs);
		}
		return out;
	}

	int ParseSeekSecondsToMs(const CStringW& text, int fallbackMs)
	{
		CStringW trimmed = text;
		trimmed.Trim();
		trimmed.Replace(L',', L'.');
		if (trimmed.IsEmpty()) {
			return fallbackMs;
		}
		wchar_t* endPtr = nullptr;
		const double val = wcstod(trimmed.GetString(), &endPtr);
		if (endPtr == trimmed.GetString() || !std::isfinite(val)) {
			return fallbackMs;
		}
		const double clamped = std::clamp(val, 0.1, 3600.0);
		return static_cast<int>(std::llround(clamped * 1000.0));
	}
}

IMPLEMENT_DYNAMIC(CPPageMpcPe, CPPageBase)

CPPageMpcPe::CPPageMpcPe()
	: CPPageBase(CPPageMpcPe::IDD, CPPageMpcPe::IDD)
{
}

CPPageMpcPe::~CPPageMpcPe()
{
}

void CPPageMpcPe::DoDataExchange(CDataExchange* pDX)
{
	__super::DoDataExchange(pDX);
	DDX_Control(pDX, IDC_PE_PAGE_THEME_COMBO, m_themeCombo);
	DDX_Control(pDX, IDC_PE_PAGE_HUD_POS_COMBO, m_hudPosCombo);
	DDX_Control(pDX, IDC_PE_PAGE_EQ_COMBO, m_eqCombo);
	DDX_Control(pDX, IDC_PE_PAGE_HDR_NITS_COMBO, m_hdrNitsCombo);
	DDX_Text(pDX, IDC_PE_PAGE_SEEK_SMALL_EDIT, m_strSeekSmall);
	DDX_Text(pDX, IDC_PE_PAGE_SEEK_MED_EDIT, m_strSeekMed);
	DDX_Text(pDX, IDC_PE_PAGE_SEEK_LARGE_EDIT, m_strSeekLarge);
	DDX_Check(pDX, IDC_PE_PAGE_SEEK_KEYFRAME_CHK, m_bSeekKeyframe);
	DDX_Text(pDX, IDC_PE_PAGE_SEEK_DELAY_EDIT, m_nSeekDelayMs);
	DDX_Check(pDX, IDC_PE_PAGE_HUD_SHOW, m_bHudShow);
	DDX_Check(pDX, IDC_PE_PAGE_HUD_DL, m_bHudDl);
	DDX_Check(pDX, IDC_PE_PAGE_HUD_FWD, m_bHudFwd);
	DDX_Check(pDX, IDC_PE_PAGE_HUD_PING, m_bHudPing);
	DDX_Check(pDX, IDC_PE_PAGE_HUD_UL, m_bHudUl);
	DDX_Check(pDX, IDC_PE_PAGE_HUD_BUF, m_bHudBuf);
	DDX_Check(pDX, IDC_PE_PAGE_YTDLP_CHK, m_bYtDlp);
	DDX_Check(pDX, IDC_PE_PAGE_AUTOPROFILES_CHK, m_bAutoProfiles);
	DDX_Check(pDX, IDC_PE_PAGE_AUTOSKIP_CHK, m_bAutoSkip);
	DDX_Check(pDX, IDC_PE_PAGE_NIGHTMODE_CHK, m_bNightMode);
	DDX_Check(pDX, IDC_PE_PAGE_LOUDNESS_CHK, m_bLoudness);
	DDX_Check(pDX, IDC_PE_PAGE_PITCH_CHK, m_bPitchSpeed);
	DDX_Check(pDX, IDC_PE_PAGE_WATCHLATER_CHK, m_bWatchLater);
	DDX_Check(pDX, IDC_PE_PAGE_TRACKRULES_CHK, m_bTrackRules);
	DDX_Check(pDX, IDC_PE_PAGE_IPC_CHK, m_bIpcEnabled);
}

BEGIN_MESSAGE_MAP(CPPageMpcPe, CPPageBase)
	ON_CBN_SELCHANGE(IDC_PE_PAGE_THEME_COMBO, OnAnySettingChanged)
	ON_CBN_SELCHANGE(IDC_PE_PAGE_HUD_POS_COMBO, OnAnySettingChanged)
	ON_CBN_SELCHANGE(IDC_PE_PAGE_EQ_COMBO, OnAnySettingChanged)
	ON_CBN_SELCHANGE(IDC_PE_PAGE_HDR_NITS_COMBO, OnAnySettingChanged)
	ON_EN_CHANGE(IDC_PE_PAGE_SEEK_SMALL_EDIT, OnAnySettingChanged)
	ON_EN_CHANGE(IDC_PE_PAGE_SEEK_MED_EDIT, OnAnySettingChanged)
	ON_EN_CHANGE(IDC_PE_PAGE_SEEK_LARGE_EDIT, OnAnySettingChanged)
	ON_EN_CHANGE(IDC_PE_PAGE_SEEK_DELAY_EDIT, OnAnySettingChanged)
	ON_BN_CLICKED(IDC_PE_PAGE_SEEK_KEYFRAME_CHK, OnAnySettingChanged)
	ON_BN_CLICKED(IDC_PE_PAGE_HUD_SHOW, OnAnySettingChanged)
	ON_BN_CLICKED(IDC_PE_PAGE_HUD_DL, OnAnySettingChanged)
	ON_BN_CLICKED(IDC_PE_PAGE_HUD_FWD, OnAnySettingChanged)
	ON_BN_CLICKED(IDC_PE_PAGE_HUD_PING, OnAnySettingChanged)
	ON_BN_CLICKED(IDC_PE_PAGE_HUD_UL, OnAnySettingChanged)
	ON_BN_CLICKED(IDC_PE_PAGE_HUD_BUF, OnAnySettingChanged)
	ON_BN_CLICKED(IDC_PE_PAGE_YTDLP_CHK, OnAnySettingChanged)
	ON_BN_CLICKED(IDC_PE_PAGE_AUTOPROFILES_CHK, OnAnySettingChanged)
	ON_BN_CLICKED(IDC_PE_PAGE_AUTOSKIP_CHK, OnAnySettingChanged)
	ON_BN_CLICKED(IDC_PE_PAGE_NIGHTMODE_CHK, OnAnySettingChanged)
	ON_BN_CLICKED(IDC_PE_PAGE_LOUDNESS_CHK, OnAnySettingChanged)
	ON_BN_CLICKED(IDC_PE_PAGE_PITCH_CHK, OnAnySettingChanged)
	ON_BN_CLICKED(IDC_PE_PAGE_WATCHLATER_CHK, OnAnySettingChanged)
	ON_BN_CLICKED(IDC_PE_PAGE_TRACKRULES_CHK, OnAnySettingChanged)
	ON_BN_CLICKED(IDC_PE_PAGE_IPC_CHK, OnAnySettingChanged)
	ON_BN_CLICKED(IDC_PE_PAGE_OPEN_STREAM_BTN, OnBnClickedOpenStream)
	ON_BN_CLICKED(IDC_PE_PAGE_CHECK_UPD_BTN, OnBnClickedCheckUpdates)
END_MESSAGE_MAP()

BOOL CPPageMpcPe::OnInitDialog()
{
	__super::OnInitDialog();

	const CAppSettings& s = AfxGetAppSettings();

	m_themeCombo.ResetContent();
	m_themeCombo.AddString(L"Black Classic (OG Dark)");
	m_themeCombo.AddString(L"White Classic (OG Light)");
	m_themeCombo.AddString(L"Pink Black (Pink Dark)");
	m_themeCombo.AddString(L"Pink White (Pink Light Gradient)");
	m_themeCombo.SetCurSel(std::clamp(s.nPeThemeMode, 0, 3));

	m_hudPosCombo.ResetContent();
	m_hudPosCombo.AddString(L"Toolbar Gap (Default)");
	m_hudPosCombo.AddString(L"Top-Right FlyBar");
	m_hudPosCombo.SetCurSel(std::clamp(s.nStreamHudPos, 0, 1));

	m_eqCombo.ResetContent();
	m_eqCombo.AddString(L"Flat (Off)");
	m_eqCombo.AddString(L"Cinema");
	m_eqCombo.AddString(L"Night Dialogue");
	m_eqCombo.AddString(L"Bass Boost");
	m_eqCombo.AddString(L"Vocal Clarity");
	m_eqCombo.SetCurSel(std::clamp(s.nPeEqPreset, 0, 4));

	m_hdrNitsCombo.ResetContent();
	m_hdrNitsCombo.AddString(L"Off (Full White)");
	m_hdrNitsCombo.AddString(L"150 nits (Soft)");
	m_hdrNitsCombo.AddString(L"200 nits (Default)");
	m_hdrNitsCombo.AddString(L"250 nits");
	m_hdrNitsCombo.AddString(L"300 nits (Bright)");
	int nitsSel = 2;
	if (s.nPeHdrSubNits == 0) {
		nitsSel = 0;
	} else if (s.nPeHdrSubNits <= 175) {
		nitsSel = 1;
	} else if (s.nPeHdrSubNits <= 225) {
		nitsSel = 2;
	} else if (s.nPeHdrSubNits <= 275) {
		nitsSel = 3;
	} else {
		nitsSel = 4;
	}
	m_hdrNitsCombo.SetCurSel(nitsSel);

	m_strSeekSmall = FormatSeekSeconds(s.nJumpDistS);
	m_strSeekMed = FormatSeekSeconds(s.nJumpDistM);
	m_strSeekLarge = FormatSeekSeconds(s.nJumpDistL);
	m_bSeekKeyframe = s.fFastSeek ? TRUE : FALSE;
	m_nSeekDelayMs = std::clamp(s.nStreamSeekCoalesceMs, 0, 500);

	m_bHudShow = s.bStreamHudVisible ? TRUE : FALSE;
	m_bHudDl = (s.uStreamHudMask & 0x01U) ? TRUE : FALSE;
	m_bHudFwd = (s.uStreamHudMask & 0x02U) ? TRUE : FALSE;
	m_bHudPing = (s.uStreamHudMask & 0x04U) ? TRUE : FALSE;
	m_bHudUl = (s.uStreamHudMask & 0x08U) ? TRUE : FALSE;
	m_bHudBuf = (s.uStreamHudMask & 0x10U) ? TRUE : FALSE;
	m_bYtDlp = s.bYdlEnable ? TRUE : FALSE;
	m_bAutoProfiles = s.bPeAutoProfiles ? TRUE : FALSE;
	m_bAutoSkip = s.bPeAutoSkipChapters ? TRUE : FALSE;
	m_bNightMode = s.bPeNightMode ? TRUE : FALSE;
	m_bLoudness = s.bPeLoudnessNorm ? TRUE : FALSE;
	m_bPitchSpeed = s.bPePitchSpeed ? TRUE : FALSE;
	m_bWatchLater = s.bPeWatchLater ? TRUE : FALSE;
	m_bTrackRules = s.bPeSmartTrackRules ? TRUE : FALSE;
	m_bIpcEnabled = s.bPeIpcEnabled ? TRUE : FALSE;

	UpdateData(FALSE);
	return TRUE;
}

BOOL CPPageMpcPe::OnSetActive()
{
	const BOOL ok = __super::OnSetActive();
	if (::IsWindow(m_themeCombo.GetSafeHwnd())) {
		const CAppSettings& s = AfxGetAppSettings();
		m_themeCombo.SetCurSel(std::clamp(s.nPeThemeMode, 0, 3));
		m_strSeekSmall = FormatSeekSeconds(s.nJumpDistS);
		m_strSeekMed = FormatSeekSeconds(s.nJumpDistM);
		m_strSeekLarge = FormatSeekSeconds(s.nJumpDistL);
		m_bSeekKeyframe = s.fFastSeek ? TRUE : FALSE;
		m_nSeekDelayMs = std::clamp(s.nStreamSeekCoalesceMs, 0, 500);
		UpdateData(FALSE);
	}
	return ok;
}

BOOL CPPageMpcPe::OnApply()
{
	UpdateData(TRUE);

	CAppSettings& s = AfxGetAppSettings();
	const int prevTheme = s.nPeThemeMode;
	const int prevEq = s.nPeEqPreset;
	const bool prevNight = s.bPeNightMode;
	const bool prevLoudness = s.bPeLoudnessNorm;
	const bool prevPitch = s.bPePitchSpeed;
	const bool prevIpc = s.bPeIpcEnabled;
	const int prevHdrNits = s.nPeHdrSubNits;
	const bool prevHudShow = s.bStreamHudVisible;
	const int prevHudPos = s.nStreamHudPos;
	const UINT prevHudMask = s.uStreamHudMask;

	const int newTheme = std::clamp(m_themeCombo.GetCurSel(), 0, 3);

	s.nJumpDistS = ParseSeekSecondsToMs(m_strSeekSmall, s.nJumpDistS);
	s.nJumpDistM = ParseSeekSecondsToMs(m_strSeekMed, s.nJumpDistM);
	s.nJumpDistL = ParseSeekSecondsToMs(m_strSeekLarge, s.nJumpDistL);
	s.fFastSeek = (m_bSeekKeyframe != FALSE);
	s.nStreamSeekCoalesceMs = std::clamp(m_nSeekDelayMs, 0, 500);

	m_strSeekSmall = FormatSeekSeconds(s.nJumpDistS);
	m_strSeekMed = FormatSeekSeconds(s.nJumpDistM);
	m_strSeekLarge = FormatSeekSeconds(s.nJumpDistL);
	m_nSeekDelayMs = s.nStreamSeekCoalesceMs;
	UpdateData(FALSE);

	s.bStreamHudVisible = (m_bHudShow != FALSE);
	s.nStreamHudPos = std::clamp(m_hudPosCombo.GetCurSel(), 0, 1);
	UINT mask = 0U;
	if (m_bHudDl)   { mask |= 0x01U; }
	if (m_bHudFwd)  { mask |= 0x02U; }
	if (m_bHudPing) { mask |= 0x04U; }
	if (m_bHudUl)   { mask |= 0x08U; }
	if (m_bHudBuf)  { mask |= 0x10U; }
	s.uStreamHudMask = mask;
	s.bYdlEnable = (m_bYtDlp != FALSE);
	s.bPeAutoProfiles = (m_bAutoProfiles != FALSE);
	s.bPeAutoSkipChapters = (m_bAutoSkip != FALSE);
	s.nPeEqPreset = std::clamp(m_eqCombo.GetCurSel(), 0, 4);
	static constexpr int kNitsMap[5] = { 0, 150, 200, 250, 300 };
	s.nPeHdrSubNits = kNitsMap[std::clamp(m_hdrNitsCombo.GetCurSel(), 0, 4)];
	s.bPeNightMode = (m_bNightMode != FALSE);
	s.bPeLoudnessNorm = (m_bLoudness != FALSE);
	s.bPePitchSpeed = (m_bPitchSpeed != FALSE);
	s.bPeWatchLater = (m_bWatchLater != FALSE);
	s.bPeSmartTrackRules = (m_bTrackRules != FALSE);
	s.bPeIpcEnabled = (m_bIpcEnabled != FALSE);

	const bool audioDspChanged = (s.nPeEqPreset != prevEq)
		|| (s.bPeNightMode != prevNight)
		|| (s.bPeLoudnessNorm != prevLoudness)
		|| (s.bPePitchSpeed != prevPitch);
	const bool ipcChanged = (s.bPeIpcEnabled != prevIpc);
	const bool hudChanged = (s.bStreamHudVisible != prevHudShow)
		|| (s.nStreamHudPos != prevHudPos)
		|| (s.uStreamHudMask != prevHudMask);
	const bool hdrNitsChanged = (s.nPeHdrSubNits != prevHdrNits);

	if (auto* pMain = AfxGetMainFrame()) {
		if (newTheme != prevTheme) {
			pMain->ApplyPeThemePresetLive(newTheme);
			if (auto* pSheet = dynamic_cast<CPPageSheet*>(GetParent())) {
				pSheet->RefreshPeThemeLive();
			}
		}
		if (audioDspChanged) {
			pMain->ApplyPeAudioDspLive();
		}
		if (ipcChanged) {
			pMain->SyncPeIpcServerState();
		}
		if (hudChanged) {
			pMain->RefreshStreamHudTargets();
		}
		if (hdrNitsChanged) {
			CStringW curLow = pMain->GetCurFileName();
			curLow.MakeLower();
			const bool isHdrCur = (curLow.Find(L"hdr") >= 0 || curLow.Find(L"dolby") >= 0 || curLow.Find(L"dovi") >= 0 || curLow.Find(L".dv.") >= 0 || curLow.Find(L"hlg") >= 0);
			pMain->ApplyPeHdrSubNitCapLive(s.nPeHdrSubNits > 0 && isHdrCur);
		}
	} else {
		s.nPeThemeMode = newTheme;
	}
	s.SaveSettings();

	return __super::OnApply();
}

void CPPageMpcPe::OnAnySettingChanged()
{
	SetModified();
}

void CPPageMpcPe::OnBnClickedOpenStream()
{
	if (auto* pMain = AfxGetMainFrame()) {
		pMain->PostMessageW(WM_COMMAND, ID_FILE_OPENSTREAM);
	}
}

void CPPageMpcPe::OnBnClickedCheckUpdates()
{
	UpdateChecker::CheckForUpdate(false);
}
