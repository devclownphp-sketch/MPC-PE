/*
 * (C) 2003-2006 Gabest
 * (C) 2006-2025 see Authors.txt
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
#include "controls/DarkTheme.h"
#include "./Controls/MenuEx.h"
#include "DSUtil/SysVersion.h"
#include "PlayerStatusBar.h"

// CPlayerStatusBar

IMPLEMENT_DYNAMIC(CPlayerStatusBar, CDialogBar)

CPlayerStatusBar::CPlayerStatusBar(CMainFrame* pMainFrame)
	: m_pMainFrame(pMainFrame)
	, m_status(false, false)
	, m_time(true, false)
{
}

BOOL CPlayerStatusBar::Create(CWnd* pParentWnd)
{
	if (!__super::Create(pParentWnd, IDD_PLAYERSTATUSBAR, WS_CHILD | WS_VISIBLE | CBRS_ALIGN_BOTTOM, IDD_PLAYERSTATUSBAR)) {
		return FALSE;
	}

	ScaleFontInternal();

	return TRUE;
}

BOOL CPlayerStatusBar::PreCreateWindow(CREATESTRUCT& cs)
{
	VERIFY(CDialogBar::PreCreateWindow(cs));

	m_dwStyle &= ~CBRS_BORDER_TOP;
	m_dwStyle &= ~CBRS_BORDER_BOTTOM;

	return TRUE;
}

CSize CPlayerStatusBar::CalcFixedLayout(BOOL bStretch, BOOL bHorz)
{
	CSize ret = __super::CalcFixedLayout(bStretch, bHorz);
	ret.cy = m_pMainFrame->ScaleSystemToMonitorY(ret.cy);
	return ret;
}

void CPlayerStatusBar::ScaleFont()
{
	m_status.ScaleFont();
	m_time.ScaleFont();

	ScaleFontInternal();
}

void CPlayerStatusBar::SetMenu()
{
	m_TimeMenu.DestroyMenu();

	m_TimeMenu.CreatePopupMenu();
	m_TimeMenu.AppendMenuW(MF_STRING | MF_UNCHECKED, ID_SHOW_MILLISECONDS, ResStr(ID_SHOW_MILLISECONDS));

	m_pMainFrame->SetColorMenu(m_TimeMenu);
}

void CPlayerStatusBar::ScaleFontInternal()
{
	m_font.DeleteObject();

	m_font.CreateFontW(m_pMainFrame->ScaleY(13), 0, 0, 0, FW_NORMAL, 0, 0, 0, DEFAULT_CHARSET,
					   OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, DEFAULT_QUALITY, DEFAULT_PITCH | FF_DONTCARE,
					   L"Tahoma");
}

int CPlayerStatusBar::OnCreate(LPCREATESTRUCT lpCreateStruct)
{
	if (CDialogBar::OnCreate(lpCreateStruct) == -1) {
		return -1;
	}

	CRect r;
	r.SetRectEmpty();

	m_type.Create(L"", WS_CHILD | WS_VISIBLE | SS_ICON, r, this, IDC_STATIC1);
	m_status.Create(L"", WS_CHILD | WS_VISIBLE | SS_OWNERDRAW, r, this, IDC_PLAYERSTATUS);
	m_status.SetWindowPos(&m_time, 0, 0, 0, 0, SWP_NOMOVE|SWP_NOSIZE);
	m_time.Create(L"", WS_CHILD | WS_VISIBLE | SS_OWNERDRAW, r, this, IDC_PLAYERTIME);

	Relayout();

	SetMenu();

	return 0;
}

void CPlayerStatusBar::Relayout()
{
	CAppSettings& s = AfxGetAppSettings();

	m_type.ShowWindow(SW_HIDE);
	m_status.ShowWindow(SW_HIDE);
	m_time.ShowWindow(SW_HIDE);
	s.strTimeOnSeekBar = GetStatusTimer();
}

void CPlayerStatusBar::Clear()
{
	m_status.SetWindowTextW(L"");
	m_time.SetWindowTextW(L"");

	SetStatusBitmap(0);

	Relayout();

	Invalidate();
}

void CPlayerStatusBar::SetStatusBitmap(UINT id)
{
	if (m_bmid == id) {
		return;
	}

	if (m_bm.m_hObject) {
		m_bm.DeleteObject();
	}

	if (id) {
		m_bm.Attach(::LoadBitmapW(AfxGetInstanceHandle(), MAKEINTRESOURCEW(id)));
	}

	m_bmid = id;

	Relayout();

	Invalidate();
}

void CPlayerStatusBar::SetStatusMessage(CString str)
{
	str.Trim();
	str.Replace(L"&", L"&&");
	m_status.SetWindowTextW(str);

	Relayout();

	Invalidate();
}

CString CPlayerStatusBar::GetStatusTimer()
{
	CString strResult;
	m_time.GetWindowTextW(strResult);

	return strResult;
}

void CPlayerStatusBar::SetStatusTimer(CString str)
{
	if (GetStatusTimer() != str) {
		m_time.SetRedraw(FALSE);
		str.Trim();
		m_time.SetWindowTextW(str);
		m_time.SetRedraw(TRUE);

		Relayout();
		Invalidate();
	}
}

void CPlayerStatusBar::SetStatusTimer(REFERENCE_TIME rtNow, REFERENCE_TIME rtDur, bool bShowMilliSecs, const GUID& timeFormat)
{
	const bool bRemainingTime = AfxGetAppSettings().bRemainingTime && rtDur > 0;
	const bool bShowZeroHours = AfxGetAppSettings().bShowZeroHours && rtDur >= (UNITS * 3600);

	REFERENCE_TIME rt = bRemainingTime ? rtDur - rtNow : rtNow;

	CStringW strPos, strDur;

	if (timeFormat == TIME_FORMAT_MEDIA_TIME) {
		if (bShowMilliSecs) {
			strPos = ReftimeToString(rt, bShowZeroHours);
			strDur = ReftimeToString(rtDur, false);
		} else {
			strPos = ReftimeToString2(rt, bShowZeroHours);
			strDur = ReftimeToString2(rtDur, false);
		}
	} else if (timeFormat == TIME_FORMAT_FRAME) {
		strPos.Format(L"%I64d", rt);
		strDur.Format(L"%I64d", rtDur);
	}

	CStringW str;
	if (rtDur > 0 && rtNow < rtDur) {
		if (bRemainingTime) {
			str = L"- " + strPos + L" / " + strDur;
		} else {
			str = strPos + L" / " + strDur;
		}
	} else {
		str = strPos;
	}

	SetStatusTimer(str);
}

void CPlayerStatusBar::ShowTimer(bool fShow)
{
	m_time.ShowWindow(fShow ? SW_SHOW : SW_HIDE);

	Relayout();

	Invalidate();
}

BEGIN_MESSAGE_MAP(CPlayerStatusBar, CDialogBar)
	ON_WM_ERASEBKGND()
	ON_WM_PAINT()
	ON_WM_SIZE()
	ON_WM_CREATE()
	ON_WM_LBUTTONDOWN()
	ON_WM_RBUTTONDOWN()
	ON_WM_SETCURSOR()
	ON_WM_CTLCOLOR()
	ON_WM_DRAWITEM()
	ON_WM_MEASUREITEM()
END_MESSAGE_MAP()

// CPlayerStatusBar message handlers

BOOL CPlayerStatusBar::OnEraseBkgnd(CDC* pDC)
{
	CAppSettings& s = AfxGetAppSettings();
	CRect r;

	if (!s.bUseDarkTheme) {
		for (CWnd* pChild = GetWindow(GW_CHILD); pChild; pChild = pChild->GetNextWindow()) {
			if (!pChild->IsWindowVisible()) {
				continue;
			}

			pChild->GetClientRect(&r);
			pChild->MapWindowPoints(this, &r);
			pDC->ExcludeClipRect(&r);
		}

		GetClientRect(&r);

		if (m_pMainFrame->m_pLastBar != this || m_pMainFrame->m_bFullScreen) {
			r.InflateRect(0, 0, 0, 1);
		}

		if (m_pMainFrame->m_bFullScreen) {
			r.InflateRect(1, 0, 1, 0);
		}

		pDC->Draw3dRect(&r, GetSysColor(COLOR_3DSHADOW), GetSysColor(COLOR_3DHILIGHT));
		r.DeflateRect(1, 1);
		pDC->FillSolidRect(&r, 0);
	}

	return TRUE;
}

void CPlayerStatusBar::OnPaint()
{
	CPaintDC dc(this);

	if (GetSafeHwnd()) {
		Relayout();
	}

	CAppSettings& s = AfxGetAppSettings();
	CRect r;
	GetClientRect(&r);
	if (r.IsRectEmpty()) {
		return;
	}

	CDC memdc;
	memdc.CreateCompatibleDC(&dc);

	CBitmap bmPaint;
	bmPaint.CreateCompatibleBitmap(&dc, r.Width(), r.Height());
	CBitmap* pOldBmp = memdc.SelectObject(&bmPaint);

	const COLORREF top = DarkTheme::PeSlotColor(33);
	const COLORREF bot = DarkTheme::PeSlotColor(34);
	const COLORREF divClr = DarkTheme::PeSlotColor(35);
	const COLORREF txtClr = DarkTheme::PeSlotColor(36);

	GRADIENT_RECT gr = { 0, 1 };
	TRIVERTEX tv[2] = {
		{ r.left, r.top, static_cast<COLOR16>(GetRValue(top) << 8), static_cast<COLOR16>(GetGValue(top) << 8), static_cast<COLOR16>(GetBValue(top) << 8), 0xFF00 },
		{ r.right, r.bottom, static_cast<COLOR16>(GetRValue(bot) << 8), static_cast<COLOR16>(GetGValue(bot) << 8), static_cast<COLOR16>(GetBValue(bot) << 8), 0xFF00 },
	};
	memdc.GradientFill(tv, 2, &gr, 1, GRADIENT_FILL_RECT_V);

	memdc.SetBkMode(TRANSPARENT);

	CPen penDiv(PS_SOLID, 1, divClr);
	CPen* pOldPen = memdc.SelectObject(&penDiv);
	memdc.MoveTo(r.left, r.top);
	memdc.LineTo(r.right, r.top);
	memdc.SelectObject(pOldPen);

	memdc.SetTextColor(txtClr);
	CFont* pOldFont = memdc.SelectObject(&m_font);

	CString str = GetStatusTimer();
	int strlen = str.GetLength();
	s.strTimeOnSeekBar = str;

	const LONG xOffset = 7;
	CRect rcContent = r;
	rcContent.top += 1;

	m_time_rect2.SetRectEmpty();
	LONG timeReserved = 0;
	if (strlen > 0) {
		const LONG textWidth = memdc.GetTextExtent(str).cx;
		timeReserved = textWidth + xOffset * 2;
		CRect rt = rcContent;
		m_time_rect2        = rt;
		m_time_rect2.right  = rt.right;
		m_time_rect2.top    = rt.top;
		m_time_rect2.left   = rt.right - textWidth - xOffset;
		m_time_rect2.bottom = rt.bottom;
		rt.right -= xOffset;
		memdc.DrawText(str, strlen, &rt, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
	}

	m_status.GetWindowTextW(str);
	strlen = str.GetLength();
	if (strlen > 0) {
		CRect rt = rcContent;
		rt.left += xOffset;
		if (timeReserved > 0) {
			rt.right = std::max(rt.left, rt.right - timeReserved);
		}
		memdc.DrawText(str, strlen, &rt, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
	}

	memdc.SelectObject(pOldFont);
	dc.BitBlt(r.left, r.top, r.Width(), r.Height(), &memdc, 0, 0, SRCCOPY);
	memdc.SelectObject(pOldBmp);
}

void CPlayerStatusBar::OnSize(UINT nType, int cx, int cy)
{
	CDialogBar::OnSize(nType, cx, cy);

	Relayout();

	Invalidate();
}

void CPlayerStatusBar::OnLButtonDown(UINT nFlags, CPoint point)
{
	CAppSettings& s = AfxGetAppSettings();

	if (m_time_rect.PtInRect(point) || m_time_rect2.PtInRect(point)) {
		s.bRemainingTime = !s.bRemainingTime;
		m_pMainFrame->OnTimer(2);
		return;
	}

	if (!m_pMainFrame->m_bFullScreen && !m_pMainFrame->IsZoomed()) {
		CRect r;
		GetClientRect(r);
		CPoint p = point;

		MapWindowPoints(m_pMainFrame, &point, 1);

		m_pMainFrame->PostMessageW(WM_NCLBUTTONDOWN,
							(p.x >= r.Width() - r.Height() && !m_pMainFrame->IsCaptionHidden()) ? HTBOTTOMRIGHT :
							HTCAPTION,
							MAKELPARAM(point.x, point.y));
	}
}

void CPlayerStatusBar::OnRButtonDown(UINT nFlags, CPoint point)
{
	WINDOWPLACEMENT wp;
	wp.length = sizeof(wp);
	m_pMainFrame->GetWindowPlacement(&wp);

	if (m_time_rect.PtInRect(point) || m_time_rect2.PtInRect(point)) {
		CAppSettings& s = AfxGetAppSettings();
		m_TimeMenu.CheckMenuItem(ID_SHOW_MILLISECONDS, s.bShowMilliSecs ? MF_CHECKED : MF_UNCHECKED);

		CPoint p = point;
		::MapWindowPoints(m_hWnd, HWND_DESKTOP, &p, 1);

		UINT id = m_TimeMenu.TrackPopupMenu(TPM_LEFTBUTTON | TPM_RETURNCMD, p.x, p.y, this);

		if (id == ID_SHOW_MILLISECONDS) {
			s.bShowMilliSecs = !s.bShowMilliSecs;
		}

		return;
	}

	__super::OnRButtonDown(nFlags, point);
}

BOOL CPlayerStatusBar::OnSetCursor(CWnd* pWnd, UINT nHitTest, UINT message)
{
	WINDOWPLACEMENT wp;
	wp.length = sizeof(wp);
	m_pMainFrame->GetWindowPlacement(&wp);

	CPoint p;
	GetCursorPos(&p);
	ScreenToClient(&p);

	if (m_time_rect.PtInRect(p) || m_time_rect2.PtInRect(p)) {
		SetCursor(LoadCursorW(nullptr, IDC_HAND));
		return TRUE;
	}

	if (!m_pMainFrame->m_bFullScreen && wp.showCmd != SW_SHOWMAXIMIZED) {
		CRect r;
		GetClientRect(r);
		if (p.x >= r.Width()-r.Height() && !m_pMainFrame->IsCaptionHidden()) {
			SetCursor(LoadCursorW(nullptr, IDC_SIZENWSE));
			return TRUE;
		}
	}

	return CDialogBar::OnSetCursor(pWnd, nHitTest, message);
}

void CPlayerStatusBar::OnDrawItem(int nIDCtl, LPDRAWITEMSTRUCT lpDrawItemStruct)
{
	if (!nIDCtl && lpDrawItemStruct->CtlType == ODT_MENU && AfxGetAppSettings().bUseDarkTheme && AfxGetAppSettings().bDarkMenu) {
		CMenuEx::DrawItem(lpDrawItemStruct);
		return;
	}

	__super::OnDrawItem(nIDCtl, lpDrawItemStruct);
}

void CPlayerStatusBar::OnMeasureItem(int nIDCtl, LPMEASUREITEMSTRUCT lpMeasureItemStruct)
{
	if (!nIDCtl && lpMeasureItemStruct->CtlType == ODT_MENU && AfxGetAppSettings().bUseDarkTheme && AfxGetAppSettings().bDarkMenu) {
		CMenuEx::MeasureItem(lpMeasureItemStruct);
		return;
	}

	__super::OnMeasureItem(nIDCtl, lpMeasureItemStruct);
}


HBRUSH CPlayerStatusBar::OnCtlColor(CDC* pDC, CWnd* pWnd, UINT nCtlColor)
{
	HBRUSH hbr = CDialogBar::OnCtlColor(pDC, pWnd, nCtlColor);

	if (!AfxGetAppSettings().bUseDarkTheme) {
		if (*pWnd == m_type) {
			hbr = GetStockBrush(BLACK_BRUSH);
		}
	}

	return hbr;
}
