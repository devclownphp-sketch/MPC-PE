#include "stdafx.h"
#include "MainFrm.h"
#include "PPageMpcPe.h"
#include "UpdateChecker.h"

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
	DDX_Control(pDX, IDC_PE_PAGE_EQ_COMBO, m_eqCombo);
	DDX_Check(pDX, IDC_PE_PAGE_HUD_SHOW, m_bHudShow);
	DDX_Check(pDX, IDC_PE_PAGE_HUD_DL, m_bHudDl);
	DDX_Check(pDX, IDC_PE_PAGE_HUD_FWD, m_bHudFwd);
	DDX_Check(pDX, IDC_PE_PAGE_HUD_PING, m_bHudPing);
	DDX_Check(pDX, IDC_PE_PAGE_HUD_UL, m_bHudUl);
	DDX_Check(pDX, IDC_PE_PAGE_HUD_BUF, m_bHudBuf);
	DDX_Text(pDX, IDC_PE_PAGE_SEEK_DELAY_EDIT, m_nSeekDelayMs);
	DDX_Check(pDX, IDC_PE_PAGE_YTDLP_CHK, m_bYtDlp);
	DDX_Check(pDX, IDC_PE_PAGE_AUTOPROFILES_CHK, m_bAutoProfiles);
	DDX_Check(pDX, IDC_PE_PAGE_AUTOSKIP_CHK, m_bAutoSkip);
	DDX_Check(pDX, IDC_PE_PAGE_NIGHTMODE_CHK, m_bNightMode);
	DDX_Check(pDX, IDC_PE_PAGE_LOUDNESS_CHK, m_bLoudness);
	DDX_Check(pDX, IDC_PE_PAGE_IPC_CHK, m_bIpcEnabled);
}

BEGIN_MESSAGE_MAP(CPPageMpcPe, CPPageBase)
	ON_CBN_SELCHANGE(IDC_PE_PAGE_THEME_COMBO, OnAnySettingChanged)
	ON_CBN_SELCHANGE(IDC_PE_PAGE_EQ_COMBO, OnAnySettingChanged)
	ON_EN_CHANGE(IDC_PE_PAGE_SEEK_DELAY_EDIT, OnAnySettingChanged)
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
	ON_BN_CLICKED(IDC_PE_PAGE_IPC_CHK, OnAnySettingChanged)
	ON_BN_CLICKED(IDC_PE_PAGE_OPEN_STREAM_BTN, OnBnClickedOpenStream)
	ON_BN_CLICKED(IDC_PE_PAGE_CHECK_UPD_BTN, OnBnClickedCheckUpdates)
END_MESSAGE_MAP()

BOOL CPPageMpcPe::OnInitDialog()
{
	__super::OnInitDialog();

	const CAppSettings& s = AfxGetAppSettings();

	m_themeCombo.ResetContent();
	m_themeCombo.AddString(L"Default Black (Classic)");
	m_themeCombo.AddString(L"Pink Dark (Pink Edition)");
	m_themeCombo.AddString(L"Pink Light (Light Edition)");
	m_themeCombo.SetCurSel(std::clamp(s.nPeThemeMode, 0, 2));

	m_eqCombo.ResetContent();
	m_eqCombo.AddString(L"Flat (Off)");
	m_eqCombo.AddString(L"Cinema");
	m_eqCombo.AddString(L"Night Dialogue");
	m_eqCombo.AddString(L"Bass Boost");
	m_eqCombo.AddString(L"Vocal Clarity");
	m_eqCombo.SetCurSel(std::clamp(s.nPeEqPreset, 0, 4));

	m_bHudShow = s.bStreamHudVisible ? TRUE : FALSE;
	m_bHudDl = (s.uStreamHudMask & 0x01U) ? TRUE : FALSE;
	m_bHudFwd = (s.uStreamHudMask & 0x02U) ? TRUE : FALSE;
	m_bHudPing = (s.uStreamHudMask & 0x04U) ? TRUE : FALSE;
	m_bHudUl = (s.uStreamHudMask & 0x08U) ? TRUE : FALSE;
	m_bHudBuf = (s.uStreamHudMask & 0x10U) ? TRUE : FALSE;
	m_nSeekDelayMs = std::clamp(s.nStreamSeekCoalesceMs, 0, 500);
	m_bYtDlp = s.bYdlEnable ? TRUE : FALSE;
	m_bAutoProfiles = s.bPeAutoProfiles ? TRUE : FALSE;
	m_bAutoSkip = s.bPeAutoSkipChapters ? TRUE : FALSE;
	m_bNightMode = s.bPeNightMode ? TRUE : FALSE;
	m_bLoudness = s.bPeLoudnessNorm ? TRUE : FALSE;
	m_bIpcEnabled = s.bPeIpcEnabled ? TRUE : FALSE;

	UpdateData(FALSE);
	return TRUE;
}

BOOL CPPageMpcPe::OnApply()
{
	UpdateData(TRUE);

	CAppSettings& s = AfxGetAppSettings();
	const int prevTheme = s.nPeThemeMode;
	const int newTheme = std::clamp(m_themeCombo.GetCurSel(), 0, 2);

	s.bStreamHudVisible = (m_bHudShow != FALSE);
	UINT mask = 0U;
	if (m_bHudDl)   { mask |= 0x01U; }
	if (m_bHudFwd)  { mask |= 0x02U; }
	if (m_bHudPing) { mask |= 0x04U; }
	if (m_bHudUl)   { mask |= 0x08U; }
	if (m_bHudBuf)  { mask |= 0x10U; }
	s.uStreamHudMask = mask;
	s.nStreamSeekCoalesceMs = std::clamp(m_nSeekDelayMs, 0, 500);
	s.bYdlEnable = (m_bYtDlp != FALSE);
	s.bPeAutoProfiles = (m_bAutoProfiles != FALSE);
	s.bPeAutoSkipChapters = (m_bAutoSkip != FALSE);
	s.nPeEqPreset = std::clamp(m_eqCombo.GetCurSel(), 0, 4);
	s.bPeNightMode = (m_bNightMode != FALSE);
	s.bPeLoudnessNorm = (m_bLoudness != FALSE);
	s.bPeIpcEnabled = (m_bIpcEnabled != FALSE);

	if (auto* pMain = AfxGetMainFrame()) {
		if (newTheme != prevTheme) {
			pMain->ApplyPeThemePresetLive(newTheme);
		}
		pMain->ApplyPeAudioDspLive();
		pMain->SyncPeIpcServerState();
		pMain->FlyBarSetPos();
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
