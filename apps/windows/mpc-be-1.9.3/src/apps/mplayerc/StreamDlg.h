#pragma once

#include <atomic>
#include <memory>
#include <thread>
#include <ExtLib/ui/ResizableLib/ResizableDialog.h>
#include "StreamClient.h"

class CMainFrame;

class CStreamDlg : public CResizableDialog
{
public:
	enum class PanelMode {
		Url = 0,
		Info = 1,
		Advanced = 2,
		Hud = 3
	};

	CStreamDlg(CMainFrame* pMainFrame, CWnd* pParent = nullptr);
	virtual ~CStreamDlg();

	enum { IDD = IDD_STREAM_DLG };

	CStringW m_url;
	CStringW m_authHeader;
	CStringW m_extraHeaders;

protected:
	static constexpr UINT WM_STREAM_PROBE_DONE = WM_APP + 201;
	static constexpr UINT WM_STREAM_AUTOPROBE_DONE = WM_APP + 202;
	static constexpr UINT_PTR TIMER_DLG_METRICS = 1;
	static constexpr UINT_PTR TIMER_DLG_AUTOPROBE = 2;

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

	CMainFrame* m_pMainFrame = nullptr;
	CEdit m_urlEdit;
	CEdit m_authEdit;
	CEdit m_extraHeadersEdit;
	CComboBox m_headroomCombo;
	HICON m_hIcon = nullptr;
	PanelMode m_mode = PanelMode::Url;
	bool m_urlValid = false;
	bool m_hasAutoProbe = false;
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
	std::atomic<bool> m_autoProbing{ false };
	std::atomic<bool> m_autoProbeCancel{ false };
	std::atomic<bool> m_probing{ false };
	std::atomic<bool> m_closing{ false };
	std::thread m_probeThread;
	std::thread m_autoProbeThread;

	virtual void DoDataExchange(CDataExchange* pDX) override;
	virtual BOOL OnInitDialog() override;

	void SetPanelMode(PanelMode mode);
	void StopWarmClient();
	ULONGLONG ComputeDualStreamHalfRateBps();
	void RestoreActiveStreamBandwidth();
	void UpdateUrlValidation();
	void ScheduleAutoProbe();
	void StartAutoProbe();
	void CancelAutoProbe();
	void UpdateBandwidthEstimate();
	void UpdateStatusSummary();
	void UpdateLiveMetricsDisplay();
	void SyncHudControlsFromSettings();
	void ApplyHudCheckboxesToSettings();
	void JoinProbeThread();
	void JoinAutoProbeThread();
	CStringW BuildRequestKey() const;
	bool ValidateStreamUrl(const CStringW& rawUrl, CStringW& outReason) const;

	DECLARE_MESSAGE_MAP()

public:
	afx_msg void OnEnChangeUrl();
	afx_msg void OnEnChangeHeaders();
	afx_msg void OnBnClickedTabUrl();
	afx_msg void OnBnClickedTabInfo();
	afx_msg void OnBnClickedTabAdvanced();
	afx_msg void OnBnClickedTabHud();
	afx_msg void OnBnClickedHudToggle();
	afx_msg void OnBnClickedHudSelectAll();
	afx_msg void OnBnClickedHudHideAll();
	afx_msg void OnCbnSelChangeEstimate();
	afx_msg void OnBnClickedOk();
	afx_msg void OnBnClickedOpenFile();
	afx_msg void OnBnClickedStopStream();
	afx_msg void OnBnClickedCancel();
	afx_msg void OnTelegramCodeEc(NMHDR* pNMHDR, LRESULT* pResult);
	afx_msg void OnTimer(UINT_PTR nIDEvent);
	afx_msg void OnDestroy();
	afx_msg LRESULT OnStreamProbeDone(WPARAM wParam, LPARAM lParam);
	afx_msg LRESULT OnStreamAutoProbeDone(WPARAM wParam, LPARAM lParam);
};
