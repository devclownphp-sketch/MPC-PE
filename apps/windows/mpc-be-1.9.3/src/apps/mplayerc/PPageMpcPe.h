#pragma once

#include "PPageBase.h"

class CPPageMpcPe : public CPPageBase
{
	DECLARE_DYNAMIC(CPPageMpcPe)

private:
	CComboBox m_themeCombo;
	CComboBox m_hudPosCombo;
	CComboBox m_eqCombo;
	CComboBox m_hdrNitsCombo;
	CStringW m_strSeekSmall;
	CStringW m_strSeekMed;
	CStringW m_strSeekLarge;
	BOOL m_bSeekKeyframe = TRUE;
	int m_nSeekDelayMs = 160;
	BOOL m_bHudShow = TRUE;
	BOOL m_bHudDl = TRUE;
	BOOL m_bHudFwd = TRUE;
	BOOL m_bHudPing = TRUE;
	BOOL m_bHudUl = TRUE;
	BOOL m_bHudBuf = TRUE;
	BOOL m_bYtDlp = TRUE;
	BOOL m_bAutoProfiles = FALSE;
	BOOL m_bAutoSkip = FALSE;
	BOOL m_bNightMode = FALSE;
	BOOL m_bLoudness = FALSE;
	BOOL m_bPitchSpeed = TRUE;
	BOOL m_bWatchLater = TRUE;
	BOOL m_bTrackRules = TRUE;
	BOOL m_bIpcEnabled = FALSE;

public:
	CPPageMpcPe();
	virtual ~CPPageMpcPe();

	enum { IDD = IDD_PPAGEMPCPE };

protected:
	virtual void DoDataExchange(CDataExchange* pDX);
	virtual BOOL OnInitDialog();
	virtual BOOL OnSetActive();
	virtual BOOL OnApply();

	DECLARE_MESSAGE_MAP()

public:
	afx_msg void OnAnySettingChanged();
	afx_msg void OnBnClickedOpenStream();
	afx_msg void OnBnClickedCheckUpdates();
};
