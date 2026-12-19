#pragma once

#include <atomic>
#include <memory>
#include <thread>
#include <vector>
#include <ExtLib/ui/ResizableLib/ResizableDialog.h>
#include "StreamClient.h"

class CMainFrame;

class CStreamDlg : public CResizableDialog
{
public:
	enum class PanelMode {
		Url = 0,
		Queue = 1,
		Failed = 2,
		Info = 3,
		Advanced = 4,
		Hud = 5
	};

	CStreamDlg(CMainFrame* pMainFrame, CWnd* pParent = nullptr, PanelMode initialMode = PanelMode::Url);
	virtual ~CStreamDlg();

	enum { IDD = IDD_STREAM_DLG };

	CStringW m_url;
	CStringW m_authHeader;
	CStringW m_extraHeaders;

protected:
	static constexpr UINT WM_STREAM_PROBE_DONE = WM_APP + 201;
	static constexpr UINT WM_STREAM_AUTOPROBE_DONE = WM_APP + 202;
	static constexpr UINT WM_STREAM_SCAN_DONE = WM_APP + 203;
	static constexpr UINT_PTR TIMER_DLG_METRICS = 1;
	static constexpr UINT_PTR TIMER_DLG_AUTOPROBE = 2;
	static constexpr UINT_PTR TIMER_DLG_AUTOSCAN = 3;

	struct ProbeResult {
		bool success = false;
		std::unique_ptr<CStreamClient> client;
		CStringW bridgeUrl;
		StreamMetadataInfo meta;
		CStringW displayTitle;
		CStringW error;
	};

	struct AutoProbeResult {
		ULONGLONG seq = 0;
		CStringW requestKey;
		bool success = false;
		std::unique_ptr<CStreamClient> client;
		CStringW bridgeUrl;
		StreamMetadataInfo meta;
		CStringW error;
	};

	struct ScanResultMsg {
		ULONGLONG seq = 0;
		bool success = false;
		bool switchToQueue = false;
		bool isRefresh = false;
		ScanLinksReport report;
		CStringW error;
	};

	CMainFrame* m_pMainFrame = nullptr;
	PanelMode m_initialMode = PanelMode::Url;
	CEdit m_urlEdit;
	CEdit m_authEdit;
	CEdit m_extraHeadersEdit;
	CComboBox m_headroomCombo;
	CComboBox m_themeCombo;
	CComboBox m_hudPosCombo;
	CListBox m_queueList;
	CListBox m_failedList;
	CBrush m_brDarkDlgBg;
	CBrush m_brDarkEditBg;
	CBrush m_brLightDlgBg;
	CBrush m_brLightEditBg;
	HICON m_hIcon = nullptr;
	PanelMode m_mode = PanelMode::Url;
	bool m_urlValid = false;
	bool m_hasAutoProbe = false;
	bool m_bSettingsDirty = false;
	bool m_bInitializingControls = false;
	bool m_playPending = false;
	bool m_bDualStreamThrottled = false;
	ULONGLONG m_capturedBaseHalfBps = 0;
	CStringW m_autoProbedKey;
	CStringW m_autoProbeError;
	CStringW m_warmBridgeUrl;
	std::unique_ptr<CStreamClient> m_warmClient;
	StreamMetadataInfo m_autoProbedMeta;
	StreamMetricsInfo m_warmMetrics;
	ULONGLONG m_autoProbeSeq = 0;
	ULONGLONG m_scanSeq = 0;
	std::atomic<bool> m_autoProbing{ false };
	std::atomic<bool> m_autoProbeCancel{ false };
	std::atomic<bool> m_probing{ false };
	std::atomic<bool> m_scanning{ false };
	std::atomic<bool> m_scanCancel{ false };
	std::atomic<bool> m_closing{ false };
	std::thread m_probeThread;
	std::thread m_autoProbeThread;
	std::thread m_scanThread;

	virtual void DoDataExchange(CDataExchange* pDX) override;
	virtual BOOL OnInitDialog() override;
	virtual BOOL PreTranslateMessage(MSG* pMsg) override;

	void SetPanelMode(PanelMode mode);
	void StopWarmClient();
	ULONGLONG ComputeDualStreamHalfRateBps();
	void RestoreActiveStreamBandwidth();
	void UpdateUrlValidation();
	void ScheduleAutoProbe();
	void StartAutoProbe();
	void CancelAutoProbe();
	void StartLinkScan(const CStringW& text, const CStringW& filePath, bool isRefresh, bool switchToQueue);
	void CancelLinkScan();
	void JoinScanThread();
	void RefreshQueueAndFailedUI();
	void UpdateFailedDetailSelection();
	void UpdateBandwidthEstimate();
	void UpdateStatusSummary();
	void UpdateLiveMetricsDisplay();
	void SyncHudControlsFromSettings();
	void SyncHudPosComboFromSettings();
	void SyncSeekControlsFromSettings();
	void SyncThemeComboFromSettings();
	void ApplyPeThemePreset(int mode);
	void MarkSettingsDirty(bool dirty);
	void EnsureThemeBrushes();
	void SyncYtDlpCheckbox();
	void JoinProbeThread();
	void JoinAutoProbeThread();
	CStringW BuildRequestKey() const;
	bool ValidateStreamUrl(const CStringW& rawUrl, CStringW& outReason) const;
	bool IsAllowedVideoOrAudioExt(const CStringW& filePath) const;

	DECLARE_MESSAGE_MAP()

public:
	afx_msg void OnEnChangeUrl();
	afx_msg void OnEnChangeHeaders();
	afx_msg void OnBnClickedTabUrl();
	afx_msg void OnBnClickedTabQueue();
	afx_msg void OnBnClickedTabFailed();
	afx_msg void OnBnClickedTabInfo();
	afx_msg void OnBnClickedTabAdvanced();
	afx_msg void OnBnClickedTabHud();
	afx_msg void OnBnClickedYtDlpToggle();
	afx_msg void OnBnClickedScanLinks();
	afx_msg void OnBnClickedQueuePlaySelected();
	afx_msg void OnBnClickedQueueRefresh();
	afx_msg void OnLbnDblclkQueueList();
	afx_msg void OnLbnSelchangeFailedList();
	afx_msg void OnBnClickedHudToggle();
	afx_msg void OnBnClickedHudSelectAll();
	afx_msg void OnBnClickedHudHideAll();
	afx_msg void OnBnClickedSeekOpenOptions();
	afx_msg void OnCbnSelChangeHudPos();
	afx_msg void OnEnChangeSeekCoalesce();
	afx_msg void OnCbnSelChangeTheme();
	afx_msg void OnBnClickedApplySettings();
	afx_msg void OnCbnSelChangeEstimate();
	afx_msg void OnBnClickedOk();
	afx_msg void OnBnClickedOpenFile();
	afx_msg void OnBnClickedCheckUpdates();
	afx_msg void OnBnClickedStopStream();
	afx_msg void OnBnClickedCancel();
	afx_msg void OnTelegramCodeEc(NMHDR* pNMHDR, LRESULT* pResult);
	afx_msg void OnCreditLinkCustomDraw(NMHDR* pNMHDR, LRESULT* pResult);
	afx_msg HBRUSH OnCtlColor(CDC* pDC, CWnd* pWnd, UINT nCtlColor);
	afx_msg BOOL OnEraseBkgnd(CDC* pDC);
	afx_msg void OnTimer(UINT_PTR nIDEvent);
	afx_msg void OnDestroy();
	afx_msg LRESULT OnStreamProbeDone(WPARAM wParam, LPARAM lParam);
	afx_msg LRESULT OnStreamAutoProbeDone(WPARAM wParam, LPARAM lParam);
	afx_msg LRESULT OnStreamScanDone(WPARAM wParam, LPARAM lParam);
};
