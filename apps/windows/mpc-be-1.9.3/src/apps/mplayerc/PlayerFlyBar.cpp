/*
 * (C) 2012-2025 see Authors.txt
 *
 * This file is part of MPC-BE.
 *
 * MPC-BE is free software; you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation; either version 3 of the License, or
 * (at your option) any later version.
 *
 * MPC-BE is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with this program.  If not, see <http://www.gnu.org/licenses/>.
 *
 */

#include "stdafx.h"
#include "MainFrm.h"
#include "DSUtil/FileHandle.h"
#include "WicUtils.h"
#include "PlayerFlyBar.h"

// CPrevView

CFlyBar::CFlyBar(CMainFrame* pMainFrame)
	: m_pMainFrame(pMainFrame)
{
}

CFlyBar::~CFlyBar()
{
	if (m_pButtonImages) {
		delete m_pButtonImages;
	}
}

HRESULT CFlyBar::Create(CWnd* pWnd)
{
	if (!CreateEx(WS_EX_TOPMOST | WS_EX_LAYERED, AfxRegisterWndClass(0), nullptr, WS_POPUP | WS_CLIPCHILDREN | WS_CLIPSIBLINGS, RECT{0,0,0,0}, pWnd, 0, nullptr)) {
		DLog(L"Failed to create Flybar Window");
		return E_FAIL;
	}
	ModifyStyleEx(WS_EX_LAYOUTRTL, WS_EX_NOINHERITLAYOUT);
	SetLayeredWindowAttributes(RGB(255, 0, 255), 150, LWA_ALPHA | LWA_COLORKEY);

	if (AfxGetAppSettings().fFlybarOnTop) {
		ShowWindow(SW_SHOWNOACTIVATE);
	}

	return S_OK;
}

IMPLEMENT_DYNAMIC(CFlyBar, CWnd)

BEGIN_MESSAGE_MAP(CFlyBar, CWnd)
	ON_WM_CREATE()
	ON_WM_LBUTTONUP()
	ON_WM_MOUSEMOVE()
	ON_WM_MOUSELEAVE()
	ON_WM_PAINT()
	ON_WM_ERASEBKGND()
END_MESSAGE_MAP()

// CFlyBar message handlers

BOOL CFlyBar::PreTranslateMessage(MSG* pMsg)
{
	m_tooltip.RelayEvent(pMsg);

	switch (pMsg->message) {
		case WM_LBUTTONDOWN :
		case WM_LBUTTONDBLCLK :
		case WM_MBUTTONDOWN :
		case WM_MBUTTONUP :
		case WM_MBUTTONDBLCLK :
		case WM_RBUTTONDOWN :
		case WM_RBUTTONUP :
		case WM_RBUTTONDBLCLK :
			GetParentFrame()->SetFocus();
			break;
	}

	return CWnd::PreTranslateMessage(pMsg);
}

BOOL CFlyBar::PreCreateWindow(CREATESTRUCT& cs)
{
	if (!CWnd::PreCreateWindow(cs)) {
		return FALSE;
	}

	cs.style &= ~WS_BORDER;

	return TRUE;
}

int CFlyBar::OnCreate(LPCREATESTRUCT lpCreateStruct)
{
	if (CWnd::OnCreate(lpCreateStruct) == -1) {
		return -1;
	}

	m_tooltip.Create(this, TTS_ALWAYSTIP);
	EnableToolTips(true);

	m_tooltip.AddTool(this, L"");
	m_tooltip.Activate(TRUE);

	m_tooltip.SetDelayTime(TTDT_AUTOPOP, -1);
	m_tooltip.SetDelayTime(TTDT_INITIAL, 500);
	m_tooltip.SetDelayTime(TTDT_RESHOW, 0);

	return 0;
}

int CFlyBar::GetStatsWidth() const
{
	const CAppSettings& s = AfxGetAppSettings();
	if (!s.bStreamHudVisible || (s.uStreamHudMask & 0x1FU) == 0) {
		return 0;
	}
	int topItems = ((s.uStreamHudMask & 0x01U) ? 1 : 0) + ((s.uStreamHudMask & 0x02U) ? 1 : 0);
	int botItems = ((s.uStreamHudMask & 0x04U) ? 1 : 0) + ((s.uStreamHudMask & 0x08U) ? 1 : 0) + ((s.uStreamHudMask & 0x10U) ? 1 : 0);
	int maxItems = (std::max)(topItems, botItems);
	int baseDp = (maxItems <= 1) ? 165 : ((maxItems == 2) ? 245 : 300);
	if (s.uStreamHudMask == 0x01U || s.uStreamHudMask == 0x02U) {
		baseDp = 175;
	}
	return m_pMainFrame ? m_pMainFrame->ScaleX(baseDp) : baseDp;
}

void CFlyBar::CalcButtonsRect()
{
	CRect rcBar;
	GetWindowRect(&rcBar);

	r_ExitIcon		= CRect(rcBar.right - 5 - (iw),     rcBar.top + 5, rcBar.right - 5,            rcBar.bottom - 5);
	r_RestoreIcon	= CRect(rcBar.right - 5 - (iw * 2), rcBar.top + 5, rcBar.right - 5 - (iw),     rcBar.bottom - 5);
	r_MinIcon		= CRect(rcBar.right - 5 - (iw * 3), rcBar.top + 5, rcBar.right - 5 - (iw * 2), rcBar.bottom - 5);
	r_FSIcon		= CRect(rcBar.right - 5 - (iw * 4), rcBar.top + 5, rcBar.right - 5 - (iw * 3), rcBar.bottom - 5);
	//
	r_InfoIcon		= CRect(rcBar.right - 5 - (iw * 6), rcBar.top + 5, rcBar.right - 5 - (iw * 5), rcBar.bottom - 5);
	r_SettingsIcon	= CRect(rcBar.right - 5 - (iw * 7), rcBar.top + 5, rcBar.right - 5 - (iw * 6), rcBar.bottom - 5);
	r_StreamIcon	= CRect(rcBar.right - 5 - (iw * 8), rcBar.top + 5, rcBar.right - 5 - (iw * 7), rcBar.bottom - 5);
	r_LockIcon		= CRect(rcBar.right - 5 - (iw * 9), rcBar.top + 5, rcBar.right - 5 - (iw * 8), rcBar.bottom - 5);
}

void CFlyBar::Scale()
{
	UpdateButtonImages();
}

bool CFlyBar::UpdateButtonImages()
{
	if (m_pMainFrame->m_svgFlybar.IsLoad()) {
		int w = 0;
		int h = m_pMainFrame->ScaleY(AfxGetAppSettings().iToolbarSize);
		if (HBITMAP hBitmap = m_pMainFrame->m_svgFlybar.Rasterize(w, h)) {
			if (w == h * 28) {
				SAFE_DELETE(m_pButtonImages);
				m_pButtonImages = DNew CImageList();
				m_pButtonImages->Create(h, h, ILC_COLOR32 | ILC_MASK, 1, 0);
				ImageList_Add(m_pButtonImages->GetSafeHandle(), hBitmap, nullptr);

				iw = h;
			}
			DeleteObject(hBitmap);
		}

		if (m_pButtonImages) {
			return true;
		}
	}

	return false;
}

void CFlyBar::DrawButton(CDC *pDC, int nImage, int x, int z)
{
	m_pButtonImages->Draw(pDC, nImage, POINT{ x - 5 - (iw * z), 5 }, ILD_NORMAL);
}

void CFlyBar::DrawTelemetry(CDC *pDC, int width, int height)
{
	if (!pDC || !m_pMainFrame || iw <= 0) {
		return;
	}
	const CAppSettings& s = AfxGetAppSettings();
	if (!s.bStreamHudVisible || (s.uStreamHudMask & 0x1FU) == 0) {
		return;
	}
	const int btnStripW = (iw * 9) + 12;
	if (width <= btnStripW + m_pMainFrame->ScaleX(70)) {
		return;
	}

	const int textRight = width - btnStripW - m_pMainFrame->ScaleX(4);
	CRect rcTop(6, 2, textRight, height / 2);
	CRect rcBot(6, height / 2, textRight, height - 2);

	CFont font;
	LOGFONTW lf = {};
	lf.lfHeight = -std::max(8, m_pMainFrame->ScaleY(8));
	lf.lfWeight = FW_SEMIBOLD;
	lf.lfQuality = CLEARTYPE_QUALITY;
	wcscpy_s(lf.lfFaceName, L"Segoe UI");
	if (!font.CreateFontIndirectW(&lf)) {
		return;
	}
	CFont* pOldFont = pDC->SelectObject(&font);
	pDC->SetBkMode(TRANSPARENT);

	const UINT mask = s.uStreamHudMask;
	const bool showDl   = (mask & 0x01U) != 0;
	const bool showFwd  = (mask & 0x02U) != 0;
	const bool showPing = (mask & 0x04U) != 0;
	const bool showUl   = (mask & 0x08U) != 0;
	const bool showBuf  = (mask & 0x10U) != 0;

	auto appendPart = [](CStringW& line, const CStringW& part) {
		if (!line.IsEmpty()) {
			line += L" | ";
		}
		line += part;
	};

	CStringW topText;
	CStringW botText;
	if (m_pMainFrame->IsStreamSessionActive()) {
		const StreamMetricsInfo& m = m_pMainFrame->GetActiveStreamMetrics();
		const StreamMetadataInfo& meta = m_pMainFrame->GetActiveStreamMeta();
		const double rxMbps = (m.rxBytesPerSec * 8.0) / 1000000.0;
		const double rxMBs = m.rxBytesPerSec / 1000000.0;
		const double txKBs = m.txBytesPerSec / 1000.0;
		const double bufMB = static_cast<double>(m.bufferedBytes) / 1000000.0;
		const double fwdMB = static_cast<double>(m.aheadBytes) / 1000000.0;

		ULONGLONG durSec = m_pMainFrame->GetActiveDurationSeconds();
		if (durSec == 0 && meta.hasDuration && meta.durationSeconds > 1.0) {
			durSec = static_cast<ULONGLONG>(meta.durationSeconds);
		}
		CStringW fwdTimeStr(L"");
		if (durSec > 0 && meta.contentLength > 0 && m.aheadBytes > 0) {
			const double avgBps = static_cast<double>(meta.contentLength) / static_cast<double>(durSec);
			if (avgBps > 1000.0) {
				const ULONGLONG fwdSec = static_cast<ULONGLONG>(static_cast<double>(m.aheadBytes) / avgBps);
				if (fwdSec >= 60) {
					fwdTimeStr.Format(L" (%llum%02llus)", fwdSec / 60ULL, fwdSec % 60ULL);
				} else {
					fwdTimeStr.Format(L" (%llus)", fwdSec);
				}
			}
		}
		CStringW fwdStr;
		if (fwdMB >= 1000.0) {
			fwdStr.Format(L"%.2fG%s", fwdMB / 1000.0, fwdTimeStr.GetString());
		} else {
			fwdStr.Format(L"%.0fM%s", fwdMB, fwdTimeStr.GetString());
		}

		if (showDl) {
			CStringW sDl;
			sDl.Format(L"DL %.1f Mbps (%.1f MB/s)", rxMbps, rxMBs);
			appendPart(topText, sDl);
		}
		if (showFwd) {
			CStringW sFwd;
			sFwd.Format(L"Fwd %s", fwdStr.GetString());
			appendPart(topText, sFwd);
		}
		if (showPing) {
			CStringW sPing;
			sPing.Format(L"Ping %llums", m.pingMs);
			appendPart(botText, sPing);
		}
		if (showUl) {
			CStringW sUl;
			sUl.Format(L"UL %.0fK", txKBs);
			appendPart(botText, sUl);
		}
		if (showBuf) {
			CStringW sBuf;
			sBuf.Format(L"Buf %.0fM", bufMB);
			appendPart(botText, sBuf);
		}

		const int peMode = AfxGetAppSettings().nPeThemeMode;
		const COLORREF clrTop = (peMode == 1) ? RGB(255, 128, 190) : (peMode == 2 ? RGB(255, 112, 180) : RGB(110, 235, 130));
		const COLORREF clrBot = (peMode == 1) ? RGB(255, 224, 240) : (peMode == 2 ? RGB(245, 245, 248) : RGB(185, 215, 240));
		if (!topText.IsEmpty() && botText.IsEmpty()) {
			pDC->SetTextColor(clrTop);
			pDC->DrawTextW(topText, CRect(6, 2, textRight, height - 2), DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
		} else if (topText.IsEmpty() && !botText.IsEmpty()) {
			pDC->SetTextColor(clrBot);
			pDC->DrawTextW(botText, CRect(6, 2, textRight, height - 2), DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
		} else {
			pDC->SetTextColor(clrTop);
			pDC->DrawTextW(topText, rcTop, DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);

			pDC->SetTextColor(clrBot);
			pDC->DrawTextW(botText, rcBot, DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
		}
	} else {
		topText = L"MPC-PE Pink Edition (@code_ec) | t.me/code_ec";
		if (showDl)   appendPart(botText, L"DL 0.0 Mbps");
		if (showFwd)  appendPart(botText, L"Fwd 0M");
		if (showPing) appendPart(botText, L"Ping --");
		if (showUl)   appendPart(botText, L"UL 0K");
		if (showBuf)  appendPart(botText, L"Buf 0M");

		const int peMode = AfxGetAppSettings().nPeThemeMode;
		const COLORREF clrIdleTop = (peMode == 2) ? RGB(255, 112, 180) : RGB(255, 128, 190);
		const COLORREF clrIdleBot = (peMode == 2) ? RGB(245, 245, 248) : RGB(196, 196, 206);
		pDC->SetTextColor(clrIdleTop);
		pDC->DrawTextW(topText, rcTop, DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);

		pDC->SetTextColor(clrIdleBot);
		pDC->DrawTextW(botText, rcBot, DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
	}

	pDC->SelectObject(pOldFont);
}

void CFlyBar::OnLButtonUp(UINT nFlags, CPoint point)
{
	m_pMainFrame->SetFocus();

	CPoint p;
	GetCursorPos(&p);
	CalcButtonsRect();

	m_btIdx = 0;

	if (r_ExitIcon.PtInRect(p)) {
		ShowWindow(SW_HIDE);
		m_pMainFrame->PostMessageW(WM_COMMAND, ID_FILE_EXIT);
	} else if (r_MinIcon.PtInRect(p)) {
		m_pMainFrame->m_bTrayIcon ? m_pMainFrame->SendMessageW(WM_SYSCOMMAND, SC_MINIMIZE, -1) : m_pMainFrame->ShowWindow(SW_SHOWMINIMIZED);
		m_pMainFrame->RepaintVideo();
	} else if (r_RestoreIcon.PtInRect(p)) {
		if (m_pMainFrame->m_bFullScreen) {
			m_pMainFrame->ToggleFullscreen(true, true);
		}
		m_pMainFrame->ShowWindow(m_pMainFrame->IsZoomed() ? SW_SHOWNORMAL : SW_SHOWMAXIMIZED);
		m_pMainFrame->RepaintVideo();
		Invalidate();
	} else if (r_SettingsIcon.PtInRect(p)) {
		m_pMainFrame->PostMessageW(WM_COMMAND, ID_VIEW_OPTIONS);
		Invalidate();
	} else if (r_StreamIcon.PtInRect(p)) {
		if (m_pMainFrame->CanShowDialog()) {
			m_pMainFrame->PostMessageW(WM_COMMAND, ID_FILE_OPENSTREAM);
		}
		Invalidate();
	} else if (r_InfoIcon.PtInRect(p)) {
		OAFilterState fs = m_pMainFrame->GetMediaState();
		if (fs != -1) {
			m_pMainFrame->PostMessageW(WM_COMMAND, ID_FILE_PROPERTIES);
		}
		Invalidate();
	} else if (r_FSIcon.PtInRect(p)) {
		m_pMainFrame->OnViewFullscreen();
		Invalidate();
	} else if (r_LockIcon.PtInRect(p)) {
		CAppSettings& s = AfxGetAppSettings();
		s.fFlybarOnTop = !s.fFlybarOnTop;
		UpdateWnd(point);
	}
}

void CFlyBar::OnMouseMove(UINT nFlags, CPoint point)
{
	SetCursor(LoadCursorW(nullptr, IDC_HAND));

	if (!m_bTrackingMouseLeave) {
		TRACKMOUSEEVENT tme = { sizeof(tme), TME_LEAVE, GetSafeHwnd() };
		if (TrackMouseEvent(&tme)) {
			m_bTrackingMouseLeave = true;
		}
	}

	UpdateWnd(point);
}

void CFlyBar::OnMouseLeave()
{
	m_bTrackingMouseLeave = false;
}

void CFlyBar::UpdateWnd(CPoint point)
{
	ClientToScreen(&point);

	CString str, str2;
	m_tooltip.GetText(str,this);

	if (r_ExitIcon.PtInRect(point)) {
		if (str != ResStr(IDS_AG_EXIT)) {
			m_tooltip.UpdateTipText(ResStr(IDS_AG_EXIT), this);
		}
		m_btIdx = 1;
	}
	else if (r_RestoreIcon.PtInRect(point)) {
		WINDOWPLACEMENT wp;
		wp.length = sizeof(wp);
		m_pMainFrame->GetWindowPlacement(&wp);

		str2 = (wp.showCmd == SW_SHOWMAXIMIZED) ? ResStr(IDS_TOOLTIP_RESTORE) : ResStr(IDS_TOOLTIP_MAXIMIZE);
		if (str != str2) {
			m_tooltip.UpdateTipText(str2, this);
		}
		m_btIdx = 2;
	}
	else if (r_MinIcon.PtInRect(point)) {
		if (str != ResStr(IDS_TOOLTIP_MINIMIZE)) {
			m_tooltip.UpdateTipText(ResStr(IDS_TOOLTIP_MINIMIZE), this);
		}
		m_btIdx = 3;
	}
	else if (r_FSIcon.PtInRect(point)) {
		str2 = m_pMainFrame->m_bFullScreen ? ResStr(IDS_TOOLTIP_WINDOW) : ResStr(IDS_TOOLTIP_FULLSCREEN);
		if (str != str2) {
			m_tooltip.UpdateTipText(str2, this);
		}
		m_btIdx = 4;
	}
	else if (r_InfoIcon.PtInRect(point)) {
		if (str != ResStr(IDS_AG_PROPERTIES)) {
			m_tooltip.UpdateTipText(ResStr(IDS_AG_PROPERTIES), this);
		}
		m_btIdx = 6;
	}
	else if (r_SettingsIcon.PtInRect(point)) {
		if (str != ResStr(IDS_AG_OPTIONS)) {
			m_tooltip.UpdateTipText(ResStr(IDS_AG_OPTIONS), this);
		}
		m_btIdx = 7;
	}
	else if (r_StreamIcon.PtInRect(point)) {
		str2 = m_pMainFrame->IsStreamSessionActive() ? L"Open Stream... (Active)" : ResStr(IDS_TOOLTIP_STREAM);
		if (str != str2) {
			m_tooltip.UpdateTipText(str2, this);
		}
		m_btIdx = 8;
	}
	else if (r_LockIcon.PtInRect(point)) {
		str2 = AfxGetAppSettings().fFlybarOnTop ? ResStr(IDS_TOOLTIP_UNLOCK) : ResStr(IDS_TOOLTIP_LOCK);
		if (str != str2) {
			m_tooltip.UpdateTipText(str2, this);
		}
		m_btIdx = 9;
	}
	else {
		CRect rcWin;
		GetWindowRect(&rcWin);
		const int statsRight = rcWin.right - 10 - (iw * 9);
		if (point.x < statsRight && m_pMainFrame && m_pMainFrame->IsStreamSessionActive()) {
			const StreamMetricsInfo& m = m_pMainFrame->GetActiveStreamMetrics();
			str2.Format(
				L"MPC-PE Pink Edition (@code_ec - t.me/code_ec) | Ping: %llums | DL: %.1f Mbps (%.2f MB/s) | UL: %.1f KB/s | Buf: %.1f MB",
				m.pingMs,
				(m.rxBytesPerSec * 8.0) / 1000000.0,
				m.rxBytesPerSec / 1000000.0,
				m.txBytesPerSec / 1000.0,
				static_cast<double>(m.bufferedBytes) / 1000000.0);
			if (str != str2) {
				m_tooltip.UpdateTipText(str2, this);
			}
		} else if (str.GetLength() > 0) {
			m_tooltip.UpdateTipText(L"", this);
		}
		SetCursor(LoadCursorW(nullptr, IDC_ARROW));
		m_btIdx = 0;
	}

	// set tooltip position
	CRect r_tooltip;
	m_tooltip.GetWindowRect(&r_tooltip);
	MONITORINFO mi = { sizeof(mi) };
	GetMonitorInfoW(MonitorFromWindow(this->m_hWnd, MONITOR_DEFAULTTONEAREST), &mi);
	CPoint p;
	p.x = std::max(0L, std::min(point.x, mi.rcMonitor.right - r_tooltip.Width()));
	const int iCursorHeight = 24;
	m_tooltip.SetWindowPos(nullptr, p.x, point.y + iCursorHeight, r_tooltip.Width(), r_tooltip.Height(), SWP_NOACTIVATE | SWP_NOZORDER);

	Invalidate();
}

void CFlyBar::OnPaint()
{
	CPaintDC dc(this);
	DrawWnd();
}

void CFlyBar::DrawWnd()
{
	CClientDC dc(this);
	if (IsWindowVisible()) {
		const CAppSettings& s = AfxGetAppSettings();

		CRect rcBar;
		GetClientRect(&rcBar);
		int x = rcBar.Width();

		WINDOWPLACEMENT wp;
		wp.length = sizeof(wp);
		m_pMainFrame->GetWindowPlacement(&wp);

		OAFilterState fs = m_pMainFrame->GetMediaState();
		CDC mdc;
		mdc.CreateCompatibleDC(&dc);
		CBitmap bm;
		bm.CreateCompatibleBitmap(&dc, x, rcBar.Height());
		CBitmap* pOldBm = mdc.SelectObject(&bm);
		mdc.SetBkMode(TRANSPARENT);
		mdc.FillSolidRect(rcBar, RGB(0, 0, 0));

		int nImage = (m_btIdx == 1) ? IMG_EXIT_A : IMG_EXIT;
		DrawButton(&mdc, nImage, x, 1);

		if (wp.showCmd == SW_SHOWMAXIMIZED) {
			nImage = (m_btIdx == 2) ? IMG_STDWND_A : IMG_STDWND;
		} else {
			nImage = (m_btIdx == 2) ? IMG_MAXWND_A : IMG_MAXWND;
		}
		DrawButton(&mdc, nImage, x, 2);

		nImage = (m_btIdx == 3) ? IMG_MINWND_A : IMG_MINWND;
		DrawButton(&mdc, nImage, x, 3);

		if (m_pMainFrame->m_bFullScreen) {
			nImage = (m_btIdx == 4) ? IMG_WINDOW_A : IMG_WINDOW;
		} else {
			nImage = (m_btIdx == 4) ? IMG_FULSCR_A : IMG_FULSCR;
		}
		DrawButton(&mdc, nImage, x, 4);

		if (fs == -1) {
			nImage = IMG_INFO_D;
		} else {
			nImage = (m_btIdx == 6) ? IMG_INFO_A : IMG_INFO;
		}
		DrawButton(&mdc, nImage, x, 6);

		nImage = (m_btIdx == 7) ? IMG_SETS_A : IMG_SETS;
		DrawButton(&mdc, nImage, x, 7);

		if (!m_pMainFrame->CanShowDialog()) {
			nImage = IMG_STREAM_D;
		} else {
			nImage = (m_btIdx == 8) ? IMG_STREAM_A : IMG_STREAM;
		}
		DrawButton(&mdc, nImage, x, 8);

		if (s.fFlybarOnTop) {
			nImage = (m_btIdx == 9) ? IMG_LOCK_A : IMG_LOCK;
		} else {
			nImage = (m_btIdx == 9) ? IMG_UNLOCK_A : IMG_UNLOCK;
		}
		DrawButton(&mdc, nImage, x, 9);

		DrawTelemetry(&mdc, x, rcBar.Height());

		dc.BitBlt(0, 0, x, rcBar.Height(), &mdc, 0, 0, SRCCOPY);

		mdc.SelectObject(pOldBm);
		bm.DeleteObject();
		mdc.DeleteDC();
	}

	m_btIdx = 0;
}

BOOL CFlyBar::OnEraseBkgnd(CDC* pDC)
{
	return TRUE;
}
