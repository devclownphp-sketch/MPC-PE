#include "stdafx.h"
#include "PPageSheet.h"
#include "controls/DarkTheme.h"
#include <ExtLib/ui/TreePropSheet/PropPageFrameDefault.h>
#include <HighDPI.h>

namespace {
	std::string WideToUtf8(const CStringW& src)
	{
		if (src.IsEmpty()) {
			return {};
		}
		const int needed = ::WideCharToMultiByte(CP_UTF8, 0, src.GetString(), src.GetLength(), nullptr, 0, nullptr, nullptr);
		if (needed <= 0) {
			return {};
		}
		std::string out(static_cast<size_t>(needed), '\0');
		::WideCharToMultiByte(CP_UTF8, 0, src.GetString(), src.GetLength(), out.data(), needed, nullptr, nullptr);
		return out;
	}

	CStringW Utf8ToWide(const std::string& src)
	{
		if (src.empty()) {
			return {};
		}
		const int needed = ::MultiByteToWideChar(CP_UTF8, 0, src.data(), static_cast<int>(src.size()), nullptr, 0);
		if (needed <= 0) {
			return {};
		}
		CStringW out;
		LPWSTR buf = out.GetBuffer(needed);
		::MultiByteToWideChar(CP_UTF8, 0, src.data(), static_cast<int>(src.size()), buf, needed);
		out.ReleaseBuffer(needed);
		return out;
	}

	bool ExtractJsonStringField(const std::string& obj, const char* key, std::string& outVal)
	{
		const std::string pat = std::string("\"") + key + "\":\"";
		const size_t pos = obj.find(pat);
		if (pos == std::string::npos) {
			return false;
		}
		size_t i = pos + pat.size();
		std::string val;
		while (i < obj.size()) {
			const char c = obj[i++];
			if (c == '"') {
				outVal = std::move(val);
				return true;
			}
			if (c == '\\' && i < obj.size()) {
				const char esc = obj[i++];
				switch (esc) {
				case '"':  val.push_back('"'); break;
				case '\\': val.push_back('\\'); break;
				case '/':  val.push_back('/'); break;
				case 'n':  val.push_back(' '); break;
				case 'r':  break;
				case 't':  val.push_back(' '); break;
				default:   val.push_back(esc); break;
				}
			} else {
				val.push_back(c);
			}
		}
		return false;
	}

	bool ExtractJsonUintField(const std::string& obj, const char* key, UINT& outVal)
	{
		const std::string pat = std::string("\"") + key + "\":";
		const size_t pos = obj.find(pat);
		if (pos == std::string::npos) {
			return false;
		}
		size_t i = pos + pat.size();
		while (i < obj.size() && (obj[i] == ' ' || obj[i] == '\t')) {
			++i;
		}
		if (i >= obj.size() || obj[i] < '0' || obj[i] > '9') {
			return false;
		}
		UINT v = 0;
		while (i < obj.size() && obj[i] >= '0' && obj[i] <= '9') {
			v = v * 10u + static_cast<UINT>(obj[i] - '0');
			++i;
		}
		outVal = v;
		return true;
	}

	struct OptionsSearchRow {
		UINT pageId = 0;
		UINT controlId = 0;
		CStringW title;
		CStringW pageName;
		CStringW description;
	};

	std::vector<OptionsSearchRow> ParseOptionsSearchJson(const std::string& json)
	{
		std::vector<OptionsSearchRow> rows;
		size_t pos = 0;
		while (pos < json.size()) {
			const size_t open = json.find('{', pos);
			if (open == std::string::npos) {
				break;
			}
			bool inStr = false;
			bool escaped = false;
			size_t close = std::string::npos;
			for (size_t i = open + 1; i < json.size(); ++i) {
				const char c = json[i];
				if (escaped) {
					escaped = false;
					continue;
				}
				if (c == '\\' && inStr) {
					escaped = true;
					continue;
				}
				if (c == '"') {
					inStr = !inStr;
					continue;
				}
				if (!inStr && c == '}') {
					close = i;
					break;
				}
			}
			if (close == std::string::npos) {
				break;
			}
			const std::string obj = json.substr(open, close - open + 1);
			UINT pageId = 0;
			UINT controlId = 0;
			std::string titleUtf8;
			std::string pageUtf8;
			std::string descUtf8;
			if (ExtractJsonUintField(obj, "page_id", pageId) && ExtractJsonStringField(obj, "title", titleUtf8)) {
				ExtractJsonStringField(obj, "page_name", pageUtf8);
				ExtractJsonStringField(obj, "description", descUtf8);
				ExtractJsonUintField(obj, "control_id", controlId);
				OptionsSearchRow row;
				row.pageId = pageId;
				row.controlId = controlId;
				row.title = Utf8ToWide(titleUtf8);
				row.pageName = Utf8ToWide(pageUtf8);
				row.description = Utf8ToWide(descUtf8);
				rows.push_back(std::move(row));
			}
			pos = close + 1;
		}
		return rows;
	}

	uint8_t MapVkToNavKey(WPARAM vk)
	{
		switch (vk) {
		case VK_UP:     return 0;
		case VK_DOWN:   return 1;
		case VK_LEFT:   return 2;
		case VK_RIGHT:  return 3;
		case VK_RETURN: return 4;
		case VK_SPACE:  return 5;
		case VK_ESCAPE: return 6;
		case VK_HOME:   return 7;
		case VK_END:    return 8;
		case VK_PRIOR:  return 9;
		case VK_NEXT:   return 10;
		default:        return 255;
		}
	}

	uint32_t PresetIdForNumericEdit(UINT ctrlId)
	{
		switch (ctrlId) {
		case IDC_PE_PAGE_SEEK_SMALL_EDIT: return 1;
		case IDC_PE_PAGE_SEEK_MED_EDIT:   return 2;
		case IDC_PE_PAGE_SEEK_LARGE_EDIT: return 3;
		case IDC_PE_PAGE_SEEK_DELAY_EDIT: return 4;
		default:                          return 0;
		}
	}

	uint8_t ClassifyPageControl(HWND hCtrl)
	{
		if (!hCtrl || !::IsWindow(hCtrl)) {
			return 0;
		}
		wchar_t cls[64] = {};
		::GetClassNameW(hCtrl, cls, _countof(cls));
		const LONG style = ::GetWindowLongW(hCtrl, GWL_STYLE);
		if (_wcsicmp(cls, L"Button") == 0) {
			const LONG bt = style & BS_TYPEMASK;
			if (bt == BS_CHECKBOX || bt == BS_AUTOCHECKBOX || bt == BS_3STATE || bt == BS_AUTO3STATE || bt == BS_RADIOBUTTON || bt == BS_AUTORADIOBUTTON) {
				return 1;
			}
			return 5;
		}
		if (_wcsicmp(cls, L"ComboBox") == 0) {
			return 2;
		}
		if (_wcsicmp(cls, L"Edit") == 0) {
			const UINT id = static_cast<UINT>(::GetDlgCtrlID(hCtrl));
			if (PresetIdForNumericEdit(id) != 0 || (style & ES_NUMBER) != 0) {
				return 3;
			}
			return 6;
		}
		if (_wcsicmp(cls, L"msctls_trackbar32") == 0) {
			return 4;
		}
		if (_wcsicmp(cls, L"ListBox") == 0 || _wcsicmp(cls, L"SysListView32") == 0) {
			return 7;
		}
		return 0;
	}

	std::vector<HWND> CollectFocusablePageControls(HWND hPage)
	{
		std::vector<HWND> out;
		if (!hPage || !::IsWindow(hPage)) {
			return out;
		}
		for (HWND c = ::GetWindow(hPage, GW_CHILD); c; c = ::GetWindow(c, GW_HWNDNEXT)) {
			if (!::IsWindowVisible(c) || !::IsWindowEnabled(c)) {
				continue;
			}
			const LONG style = ::GetWindowLongW(c, GWL_STYLE);
			if ((style & WS_TABSTOP) == 0) {
				continue;
			}
			out.push_back(c);
		}
		return out;
	}
}

IMPLEMENT_DYNAMIC(CPPageSheet, CTreePropSheet)

CPPageSheet::CPPageSheet(LPCWSTR pszCaption, CWnd* pParentWnd, UINT idPage)
	: CTreePropSheet(pszCaption, pParentWnd, 0)
{
	int nWidth = 256;

	if (CDPI* pDpi = dynamic_cast<CDPI*>(AfxGetMainWnd())) {
		nWidth = pDpi->ScaleX(nWidth);
	} else {
		pDpi = DNew CDPI();
		nWidth = pDpi->ScaleX(nWidth);
		delete pDpi;
	}

	SetTreeWidth(nWidth);

	AddPage(&m_player);
	AddPage(&m_formats);
	AddPage(&m_acceltbl);
	AddPage(&m_mouse);
	AddPage(&m_logo);
	AddPage(&m_interface);
	AddPage(&m_osd);
	AddPage(&m_windowsize);
	AddPage(&m_webserver);
	AddPage(&m_playback);
	AddPage(&m_dvd);
	AddPage(&m_tuner);
	AddPage(&m_youtube);
	AddPage(&m_video);
	AddPage(&m_color);
	AddPage(&m_sync);
	AddPage(&m_fullscreen);
	AddPage(&m_audio);
	AddPage(&m_soundprocessing);
	AddPage(&m_subtitles);
	AddPage(&m_subMisc);
	AddPage(&m_substyle);
	AddPage(&m_internalfilters);
	AddPage(&m_externalfilters);
	AddPage(&m_filterspriority);
	AddPage(&m_misc);
	AddPage(&m_mpcpe);

	EnableStackedTabs(FALSE);
	SetTreeViewMode(TRUE, TRUE, FALSE);

	if (!idPage) {
		idPage = AfxGetAppSettings().nLastUsedPage;
	}

	if (idPage) {
		for (int i = 0; i < GetPageCount(); i++) {
			if (GetPage(i)->m_pPSP->pszTemplate == MAKEINTRESOURCEW(idPage)) {
				SetActivePage(i);
				break;
			}
		}
	}
}

CPPageSheet::~CPPageSheet()
{
	if (m_hPeFfi) {
		::FreeLibrary(m_hPeFfi);
		m_hPeFfi = nullptr;
	}
}

void CPPageSheet::EnsurePeFfiLoaded()
{
	if (m_hPeFfi) {
		return;
	}
	const CStringW ffiPath = GetProgramDir() + L"pe_ffi.dll";
	m_hPeFfi = ::LoadLibraryExW(ffiPath, nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
}

CTreeCtrl* CPPageSheet::CreatePageTreeObject()
{
	return DNew CTreePropSheetTreeCtrl();
}

BEGIN_MESSAGE_MAP(CPPageSheet, CTreePropSheet)
	ON_WM_CONTEXTMENU()
	ON_WM_CTLCOLOR()
	ON_WM_ERASEBKGND()
	ON_WM_DRAWITEM()
	ON_WM_MEASUREITEM()
	ON_EN_CHANGE(IDC_PE_OPTS_SEARCH_EDIT, OnEnChangeOptionsSearch)
	ON_LBN_SELCHANGE(IDC_PE_OPTS_SEARCH_LIST, OnLbnSelChangeOptionsSearch)
	ON_LBN_DBLCLK(IDC_PE_OPTS_SEARCH_LIST, OnLbnDblClkOptionsSearch)
END_MESSAGE_MAP()

BOOL CPPageSheet::OnInitDialog()
{
	const bool themed = DarkTheme::IsActive() || DarkTheme::IsLightPeTheme();
	TreePropSheet::CPropPageFrameDefault::s_bDarkMode = themed;
	TreePropSheet::CPropPageFrameDefault::s_clrFace   = DarkTheme::FaceColor();
	TreePropSheet::CPropPageFrameDefault::s_clrText   = DarkTheme::TextColor();

	DarkTheme::AllowDarkModeForApp();

	BOOL bResult = __super::OnInitDialog();

	if (CTreeCtrl* pTree = GetPageTreeControl()) {
		for (HTREEITEM node = pTree->GetRootItem(); node; node = pTree->GetNextSiblingItem(node)) {
			pTree->Expand(node, TVE_EXPAND);
		}
	}

	int titleFontH = 14;
	int subFontH = 12;
	int editHeight = 25;
	int gap = 6;
	if (CDPI* pDpi = dynamic_cast<CDPI*>(AfxGetMainWnd())) {
		titleFontH = pDpi->ScaleY(14);
		subFontH = pDpi->ScaleY(12);
		editHeight = pDpi->ScaleY(25);
		gap = pDpi->ScaleY(6);
	}

	LOGFONTW lfTitle = {};
	lfTitle.lfHeight = -std::max(11, titleFontH);
	lfTitle.lfWeight = FW_SEMIBOLD;
	lfTitle.lfQuality = CLEARTYPE_QUALITY;
	wcscpy_s(lfTitle.lfFaceName, L"Segoe UI");
	m_searchTitleFont.CreateFontIndirectW(&lfTitle);

	LOGFONTW lfSub = {};
	lfSub.lfHeight = -std::max(10, subFontH);
	lfSub.lfWeight = FW_NORMAL;
	lfSub.lfQuality = CLEARTYPE_QUALITY;
	wcscpy_s(lfSub.lfFaceName, L"Segoe UI");
	m_searchSubFont.CreateFontIndirectW(&lfSub);

	if (m_bLockPage) {
		GetPageTreeControl()->EnableWindow(FALSE);
	} else if (CTreeCtrl* pTree = GetPageTreeControl()) {
		CRect rcTree;
		pTree->GetWindowRect(&rcTree);
		ScreenToClient(&rcTree);
		const int band = editHeight + gap;
		if (rcTree.Height() > band * 3) {
			pTree->MoveWindow(rcTree.left, rcTree.top + band, rcTree.Width(), rcTree.Height() - band);
			CRect rcEdit(rcTree.left, rcTree.top, rcTree.right, rcTree.top + editHeight);
			if (m_searchEdit.CreateEx(
				WS_EX_CLIENTEDGE,
				L"EDIT",
				L"",
				WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL,
				rcEdit,
				this,
				IDC_PE_OPTS_SEARCH_EDIT)) {
				m_searchEdit.SetFont(&m_searchTitleFont);
				::SendMessageW(
					m_searchEdit.GetSafeHwnd(),
					EM_SETCUEBANNER,
					TRUE,
					reinterpret_cast<LPARAM>(L"Search settings... (theme, seek, hdr, eq, yt-dlp)"));
			}
			CRect rcList(rcTree.left, rcTree.top + band, rcTree.right, rcTree.bottom);
			if (m_searchList.CreateEx(
				WS_EX_CLIENTEDGE,
				L"LISTBOX",
				L"",
				WS_CHILD | WS_TABSTOP | WS_VSCROLL | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT | LBS_OWNERDRAWFIXED | LBS_HASSTRINGS,
				rcList,
				this,
				IDC_PE_OPTS_SEARCH_LIST)) {
				m_searchList.SetFont(&m_searchTitleFont);
				int itemH = 38;
				if (CDPI* pDpi = dynamic_cast<CDPI*>(AfxGetMainWnd())) {
					itemH = pDpi->ScaleY(38);
				}
				m_searchList.SetItemHeight(0, itemH);
			}
		}
	}

	if (DarkTheme::IsActive()) {
		DarkTheme::EnableForWindow(GetSafeHwnd());
		DarkTheme::ApplyThemeToChildren(GetSafeHwnd());

		if (CTreeCtrl* pTree = GetPageTreeControl()) {
			pTree->SetBkColor(DarkTheme::FaceColor());
			pTree->SetTextColor(DarkTheme::TextColor());
			pTree->SendMessage(TVM_SETEXTENDEDSTYLE, TVS_EX_DOUBLEBUFFER, TVS_EX_DOUBLEBUFFER);
		}
	} else if (DarkTheme::IsLightPeTheme()) {
		DarkTheme::ApplyLightCaption(GetSafeHwnd());
		if (CTreeCtrl* pTree = GetPageTreeControl()) {
			pTree->SetBkColor(DarkTheme::CtrlBackColor());
			pTree->SetTextColor(DarkTheme::TextColor());
			pTree->SendMessage(TVM_SETEXTENDEDSTYLE, TVS_EX_DOUBLEBUFFER, TVS_EX_DOUBLEBUFFER);
		}
	}

	return bResult;
}

HBRUSH CPPageSheet::OnCtlColor(CDC* pDC, CWnd* pWnd, UINT nCtlColor)
{
	HBRUSH hbr = __super::OnCtlColor(pDC, pWnd, nCtlColor);

	if (HBRUSH hbrThemed = DarkTheme::OnCtlColor(pDC, nCtlColor)) {
		return hbrThemed;
	}

	return hbr;
}

BOOL CPPageSheet::OnEraseBkgnd(CDC* pDC)
{
	if (DarkTheme::IsActive() || DarkTheme::IsLightPeTheme()) {
		CRect rc;
		GetClientRect(rc);
		DarkTheme::PaintPeBackground(pDC, rc, true);
		return TRUE;
	}

	return __super::OnEraseBkgnd(pDC);
}

void CPPageSheet::OnMeasureItem(int nIDCtl, LPMEASUREITEMSTRUCT lpMeasureItemStruct)
{
	if (nIDCtl == IDC_PE_OPTS_SEARCH_LIST && lpMeasureItemStruct) {
		int itemH = 38;
		if (CDPI* pDpi = dynamic_cast<CDPI*>(AfxGetMainWnd())) {
			itemH = pDpi->ScaleY(38);
		}
		lpMeasureItemStruct->itemHeight = static_cast<UINT>(itemH);
		return;
	}
	__super::OnMeasureItem(nIDCtl, lpMeasureItemStruct);
}

void CPPageSheet::OnDrawItem(int nIDCtl, LPDRAWITEMSTRUCT lpDIS)
{
	if (nIDCtl != IDC_PE_OPTS_SEARCH_LIST || !lpDIS) {
		__super::OnDrawItem(nIDCtl, lpDIS);
		return;
	}
	CDC dc;
	dc.Attach(lpDIS->hDC);
	CRect rc(lpDIS->rcItem);
	if (lpDIS->itemID == static_cast<UINT>(-1)) {
		dc.FillSolidRect(rc, DarkTheme::CtrlBackColor());
		dc.Detach();
		return;
	}

	const bool selected = (lpDIS->itemState & ODS_SELECTED) != 0;
	const COLORREF bg = selected ? DarkTheme::SelectionBgColor() : DarkTheme::CtrlBackColor();
	const COLORREF fgTitle = selected ? DarkTheme::SelectionTextColor() : DarkTheme::TextColor();
	const COLORREF fgSub = selected ? DarkTheme::SelectionTextColor() : DarkTheme::SecondaryTextColor();

	dc.FillSolidRect(rc, bg);
	if (selected) {
		CRect rcAccent(rc.left, rc.top + 3, rc.left + 3, rc.bottom - 3);
		dc.FillSolidRect(rcAccent, DarkTheme::AccentColor());
	}

	CRect rcDiv(rc.left + 6, rc.bottom - 1, rc.right - 6, rc.bottom);
	dc.FillSolidRect(rcDiv, selected ? DarkTheme::SelectionBgColor() : DarkTheme::GridlineColor());

	CStringW titleText;
	CStringW subText;
	const size_t idx = static_cast<size_t>(lpDIS->itemID);
	if (idx < m_searchCardTitles.size()) {
		titleText = m_searchCardTitles[idx];
		subText = (idx < m_searchCardSubs.size()) ? m_searchCardSubs[idx] : L"";
	} else {
		m_searchList.GetText(static_cast<int>(lpDIS->itemID), titleText);
	}

	dc.SetBkMode(TRANSPARENT);
	const int midY = rc.top + (rc.Height() * 54) / 100;
	CRect rcTitle(rc.left + 9, rc.top + 3, rc.right - 6, midY);
	CRect rcSub(rc.left + 9, midY - 1, rc.right - 6, rc.bottom - 3);

	CFont* pOldFont = dc.SelectObject(&m_searchTitleFont);
	dc.SetTextColor(fgTitle);
	dc.DrawTextW(titleText, &rcTitle, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);

	if (!subText.IsEmpty()) {
		dc.SelectObject(&m_searchSubFont);
		dc.SetTextColor(fgSub);
		dc.DrawTextW(subText, &rcSub, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
	}

	dc.SelectObject(pOldFont);
	dc.Detach();
}

void CPPageSheet::OnContextMenu(CWnd*, CPoint)
{
}

void CPPageSheet::RefreshPeThemeLive()
{
	const bool themed = DarkTheme::IsActive() || DarkTheme::IsLightPeTheme();
	TreePropSheet::CPropPageFrameDefault::s_bDarkMode = themed;
	TreePropSheet::CPropPageFrameDefault::s_clrFace   = DarkTheme::FaceColor();
	TreePropSheet::CPropPageFrameDefault::s_clrText   = DarkTheme::TextColor();

	DarkTheme::RefreshTheme(GetSafeHwnd());

	if (CTreeCtrl* pTree = GetPageTreeControl(); pTree && ::IsWindow(pTree->GetSafeHwnd())) {
		pTree->SetBkColor(DarkTheme::IsActive() ? DarkTheme::FaceColor() : DarkTheme::CtrlBackColor());
		pTree->SetTextColor(DarkTheme::TextColor());
		pTree->Invalidate();
	}
	if (::IsWindow(m_searchList.GetSafeHwnd())) {
		m_searchList.Invalidate();
	}
	if (CPropertyPage* pActive = GetActivePage(); pActive && ::IsWindow(pActive->GetSafeHwnd())) {
		if (DarkTheme::IsActive()) {
			DarkTheme::FixGroupBoxes(pActive->GetSafeHwnd());
		}
		pActive->RedrawWindow(nullptr, nullptr, RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN | RDW_UPDATENOW);
	}
	RedrawWindow(nullptr, nullptr, RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN | RDW_UPDATENOW);
}

void CPPageSheet::SelectSearchRowAndPreview(int idx, bool moveFocusToList)
{
	if (!::IsWindow(m_searchList.GetSafeHwnd()) || m_searchPageIds.empty()) {
		return;
	}
	const int maxIdx = static_cast<int>(m_searchPageIds.size()) - 1;
	const int clamped = std::clamp(idx, 0, maxIdx);
	m_searchList.SetCurSel(clamped);
	if (moveFocusToList) {
		m_searchList.SetFocus();
	}
	const UINT pageId = m_searchPageIds[static_cast<size_t>(clamped)];
	if (pageId < static_cast<UINT>(GetPageCount())) {
		SetActivePage(static_cast<int>(pageId));
		if (moveFocusToList) {
			m_searchList.SetFocus();
		} else if (::IsWindow(m_searchEdit.GetSafeHwnd())) {
			m_searchEdit.SetFocus();
		}
	}
}

void CPPageSheet::FocusActivePageControl(UINT preferredCtrlId)
{
	CPropertyPage* pPage = GetActivePage();
	if (!pPage || !::IsWindow(pPage->GetSafeHwnd())) {
		return;
	}
	if (preferredCtrlId != 0u) {
		if (CWnd* pCtrl = pPage->GetDlgItem(static_cast<int>(preferredCtrlId))) {
			if (::IsWindowVisible(pCtrl->GetSafeHwnd()) && ::IsWindowEnabled(pCtrl->GetSafeHwnd())) {
				pCtrl->SetFocus();
				return;
			}
		}
	}
	const auto controls = CollectFocusablePageControls(pPage->GetSafeHwnd());
	if (!controls.empty()) {
		::SetFocus(controls[0]);
	}
}

void CPPageSheet::FocusLeftNavigationPane()
{
	m_hDirectEditNumeric = nullptr;
	if (::IsWindow(m_searchList.GetSafeHwnd()) && m_searchList.IsWindowVisible()) {
		m_searchList.SetFocus();
		return;
	}
	if (CTreeCtrl* pTree = GetPageTreeControl(); pTree && ::IsWindow(pTree->GetSafeHwnd())) {
		pTree->SetFocus();
		return;
	}
	if (::IsWindow(m_searchEdit.GetSafeHwnd())) {
		m_searchEdit.SetFocus();
	}
}

bool CPPageSheet::StepActiveNumericEdit(HWND hEdit, int dir, bool fast)
{
	if (!hEdit || !::IsWindow(hEdit)) {
		return false;
	}
	const UINT ctrlId = static_cast<UINT>(::GetDlgCtrlID(hEdit));
	const uint32_t presetId = PresetIdForNumericEdit(ctrlId);
	wchar_t rawBuf[64] = {};
	::GetWindowTextW(hEdit, rawBuf, _countof(rawBuf));
	double cur = _wtof(rawBuf);
	double nextVal = cur + static_cast<double>(dir * (fast ? 5 : 1));
	CStringW formatted;

	EnsurePeFfiLoaded();
	if (m_hPeFfi) {
		using StepFn = double(__cdecl*)(uint32_t, double, int32_t, int32_t);
		using ParseFn = double(__cdecl*)(uint32_t, const char*, double, char*, size_t);
		auto stepFn = reinterpret_cast<StepFn>(::GetProcAddress(m_hPeFfi, "pe_ui_nav_step_clamped"));
		auto parseFn = reinterpret_cast<ParseFn>(::GetProcAddress(m_hPeFfi, "pe_ui_nav_parse_clamped"));
		if (stepFn && parseFn) {
			nextVal = stepFn(presetId, cur, dir, fast ? 1 : 0);
			char numA[64] = {};
			sprintf_s(numA, "%.3f", nextVal);
			char fmtOut[64] = {};
			parseFn(presetId, numA, nextVal, fmtOut, sizeof(fmtOut));
			formatted = Utf8ToWide(fmtOut);
		}
	}
	if (formatted.IsEmpty()) {
		nextVal = std::clamp(nextVal, 0.0, 3600.0);
		formatted.Format(L"%.0f", nextVal);
	}
	::SetWindowTextW(hEdit, formatted);
	::SendMessageW(hEdit, EM_SETSEL, 0, -1);
	if (HWND hParent = ::GetParent(hEdit)) {
		::SendMessageW(hParent, WM_COMMAND, MAKEWPARAM(ctrlId, EN_CHANGE), reinterpret_cast<LPARAM>(hEdit));
	}
	return true;
}

bool CPPageSheet::CommitActiveNumericEdit(HWND hEdit)
{
	if (!hEdit || !::IsWindow(hEdit)) {
		return false;
	}
	const UINT ctrlId = static_cast<UINT>(::GetDlgCtrlID(hEdit));
	const uint32_t presetId = PresetIdForNumericEdit(ctrlId);
	wchar_t rawBuf[64] = {};
	::GetWindowTextW(hEdit, rawBuf, _countof(rawBuf));
	const std::string rawUtf8 = WideToUtf8(rawBuf);
	double fallback = (presetId == 1) ? 1.0 : (presetId == 2 ? 5.0 : (presetId == 3 ? 20.0 : 160.0));

	EnsurePeFfiLoaded();
	if (m_hPeFfi) {
		using ParseFn = double(__cdecl*)(uint32_t, const char*, double, char*, size_t);
		auto parseFn = reinterpret_cast<ParseFn>(::GetProcAddress(m_hPeFfi, "pe_ui_nav_parse_clamped"));
		if (parseFn) {
			char fmtOut[64] = {};
			parseFn(presetId, rawUtf8.c_str(), fallback, fmtOut, sizeof(fmtOut));
			const CStringW cleanW = Utf8ToWide(fmtOut);
			if (!cleanW.IsEmpty()) {
				::SetWindowTextW(hEdit, cleanW);
				if (HWND hParent = ::GetParent(hEdit)) {
					::SendMessageW(hParent, WM_COMMAND, MAKEWPARAM(ctrlId, EN_CHANGE), reinterpret_cast<LPARAM>(hEdit));
				}
			}
		}
	}
	return true;
}

BOOL CPPageSheet::PreTranslateMessage(MSG* pMsg)
{
	if (pMsg && pMsg->message == WM_KEYDOWN) {
		const uint8_t navKey = MapVkToNavKey(pMsg->wParam);
		if (navKey != 255) {
			const HWND hFocus = ::GetFocus();
			const HWND hEdit = m_searchEdit.GetSafeHwnd();
			const HWND hList = m_searchList.GetSafeHwnd();
			CTreeCtrl* pTree = GetPageTreeControl();
			const HWND hTree = pTree ? pTree->GetSafeHwnd() : nullptr;

			uint8_t zone = 3;
			if (::IsWindow(hEdit) && hFocus == hEdit) {
				zone = 0;
			} else if (::IsWindow(hList) && hFocus == hList) {
				zone = 1;
			} else if (::IsWindow(hTree) && hFocus == hTree) {
				zone = 2;
			}

			CPropertyPage* pActivePage = GetActivePage();
			const HWND hPage = pActivePage ? pActivePage->GetSafeHwnd() : nullptr;
			const bool inPage = (zone == 3 && hPage && hFocus && (hFocus == hPage || ::IsChild(hPage, hFocus)));
			if (zone == 3 && !inPage) {
				return __super::PreTranslateMessage(pMsg);
			}

			CStringW searchCur;
			if (::IsWindow(hEdit)) {
				m_searchEdit.GetWindowTextW(searchCur);
			}
			const bool hasText = !searchCur.IsEmpty();
			const size_t listLen = (::IsWindow(hList) && m_searchList.IsWindowVisible()) ? m_searchPageIds.size() : 0;
			const ptrdiff_t listSel = (listLen > 0) ? static_cast<ptrdiff_t>(m_searchList.GetCurSel()) : -1;
			const uint8_t ctrlKind = inPage ? ClassifyPageControl(hFocus) : 0;
			const bool directEditing = (inPage && ctrlKind == 3 && m_hDirectEditNumeric == hFocus);

			int32_t actionCode = 0;
			int32_t actionArg = 0;
			EnsurePeFfiLoaded();
			if (m_hPeFfi) {
				using RouteFn = int32_t(__cdecl*)(uint8_t, uint8_t, size_t, ptrdiff_t, uint8_t, int32_t, int32_t, int32_t*);
				auto routeFn = reinterpret_cast<RouteFn>(::GetProcAddress(m_hPeFfi, "pe_ui_nav_route_key"));
				if (routeFn) {
					actionCode = routeFn(zone, navKey, listLen, listSel, ctrlKind, hasText ? 1 : 0, directEditing ? 1 : 0, &actionArg);
				}
			}

			const bool fastStep = (::GetKeyState(VK_SHIFT) & 0x8000) != 0;

			switch (actionCode) {
			case 1:
				SelectSearchRowAndPreview(actionArg, zone == 1);
				return TRUE;
			case 2:
				if (::IsWindow(hEdit)) {
					m_searchEdit.SetFocus();
					m_searchEdit.SetSel(0, -1);
					return TRUE;
				}
				break;
			case 3:
				ActivateSearchResult(actionArg, false);
				return TRUE;
			case 4:
				if (::IsWindow(hEdit)) {
					m_searchEdit.SetWindowTextW(L"");
					m_searchEdit.SetFocus();
					return TRUE;
				}
				break;
			case 5:
				FocusActivePageControl(0u);
				return TRUE;
			case 6:
				if (m_hDirectEditNumeric == hFocus) {
					CommitActiveNumericEdit(hFocus);
					m_hDirectEditNumeric = nullptr;
				}
				FocusLeftNavigationPane();
				return TRUE;
			case 7:
				if (inPage) {
					const auto ctrls = CollectFocusablePageControls(hPage);
					for (size_t i = 0; i < ctrls.size(); ++i) {
						if (ctrls[i] == hFocus) {
							const int n = static_cast<int>(ctrls.size());
							const int next = (static_cast<int>(i) + actionArg + n) % n;
							::SetFocus(ctrls[static_cast<size_t>(next)]);
							return TRUE;
						}
					}
				}
				break;
			case 8:
				if (inPage && ctrlKind == 1) {
					::SendMessageW(hFocus, BM_CLICK, 0, 0);
					return TRUE;
				}
				break;
			case 9:
				if (inPage && ctrlKind == 2) {
					const int count = static_cast<int>(::SendMessageW(hFocus, CB_GETCOUNT, 0, 0));
					if (count > 0) {
						const int cur = static_cast<int>(::SendMessageW(hFocus, CB_GETCURSEL, 0, 0));
						const int next = (cur < 0) ? 0 : ((cur + actionArg + count) % count);
						::SendMessageW(hFocus, CB_SETCURSEL, static_cast<WPARAM>(next), 0);
						if (HWND hParent = ::GetParent(hFocus)) {
							::SendMessageW(hParent, WM_COMMAND, MAKEWPARAM(::GetDlgCtrlID(hFocus), CBN_SELCHANGE), reinterpret_cast<LPARAM>(hFocus));
						}
						return TRUE;
					}
				}
				break;
			case 10:
				if (inPage && ctrlKind == 3) {
					m_hDirectEditNumeric = nullptr;
					StepActiveNumericEdit(hFocus, actionArg, fastStep);
					return TRUE;
				}
				break;
			case 11:
				if (inPage && ctrlKind == 3) {
					if (m_hDirectEditNumeric == hFocus) {
						CommitActiveNumericEdit(hFocus);
						m_hDirectEditNumeric = nullptr;
					} else {
						m_hDirectEditNumeric = hFocus;
						::SendMessageW(hFocus, EM_SETSEL, 0, -1);
					}
					return TRUE;
				}
				break;
			case 12:
				if (inPage && ctrlKind == 4) {
					const int lo = static_cast<int>(::SendMessageW(hFocus, TBM_GETRANGEMIN, 0, 0));
					const int hi = static_cast<int>(::SendMessageW(hFocus, TBM_GETRANGEMAX, 0, 0));
					const int cur = static_cast<int>(::SendMessageW(hFocus, TBM_GETPOS, 0, 0));
					const int span = std::max(1, hi - lo);
					const int step = std::max(1, fastStep ? (span / 10) : (span / 20));
					const int next = std::clamp(cur + actionArg * step, lo, hi);
					::SendMessageW(hFocus, TBM_SETPOS, TRUE, static_cast<LPARAM>(next));
					if (HWND hParent = ::GetParent(hFocus)) {
						::SendMessageW(hParent, WM_HSCROLL, MAKEWPARAM(TB_THUMBTRACK, next), reinterpret_cast<LPARAM>(hFocus));
						::SendMessageW(hParent, WM_HSCROLL, MAKEWPARAM(TB_ENDTRACK, next), reinterpret_cast<LPARAM>(hFocus));
					}
					return TRUE;
				}
				break;
			case 13:
				if (inPage && ctrlKind == 5) {
					::SendMessageW(hFocus, BM_CLICK, 0, 0);
					return TRUE;
				}
				break;
			default:
				break;
			}
		}
	}
	return __super::PreTranslateMessage(pMsg);
}

void CPPageSheet::UpdateOptionsSearchResults()
{
	if (!::IsWindow(m_searchEdit.GetSafeHwnd()) || !::IsWindow(m_searchList.GetSafeHwnd())) {
		return;
	}
	CStringW query;
	m_searchEdit.GetWindowTextW(query);
	query.Trim();
	CTreeCtrl* pTree = GetPageTreeControl();

	if (query.IsEmpty()) {
		m_searchList.ResetContent();
		m_searchPageIds.clear();
		m_searchControlIds.clear();
		m_searchCardTitles.clear();
		m_searchCardSubs.clear();
		m_searchList.ShowWindow(SW_HIDE);
		if (pTree) {
			pTree->ShowWindow(SW_SHOW);
		}
		return;
	}

	EnsurePeFfiLoaded();
	std::vector<OptionsSearchRow> rows;
	using FormatCardFn = int32_t(__cdecl*)(const char*, const char*, const char*, size_t, size_t, char*, size_t, char*, size_t);
	FormatCardFn fmtCard = nullptr;
	if (m_hPeFfi) {
		using PeSearchJsonFn = size_t(__cdecl*)(const char*, size_t, char*, size_t);
		auto fn = reinterpret_cast<PeSearchJsonFn>(::GetProcAddress(m_hPeFfi, "pe_search_options_json"));
		fmtCard = reinterpret_cast<FormatCardFn>(::GetProcAddress(m_hPeFfi, "pe_ui_nav_format_search_card"));
		if (fn) {
			const std::string qUtf8 = WideToUtf8(query);
			std::vector<char> buf(32768, '\0');
			const size_t written = fn(qUtf8.c_str(), 28, buf.data(), buf.size());
			if (written > 0) {
				const size_t bounded = (written < buf.size()) ? written : (buf.size() - 1);
				rows = ParseOptionsSearchJson(std::string(buf.data(), bounded));
			}
		}
	}

	m_searchList.SetRedraw(FALSE);
	m_searchList.ResetContent();
	m_searchPageIds.clear();
	m_searchControlIds.clear();
	m_searchCardTitles.clear();
	m_searchCardSubs.clear();
	if (rows.empty()) {
		m_searchCardTitles.push_back(L"No matching settings");
		m_searchCardSubs.push_back(L"Try: theme, seek, hdr, eq, yt-dlp, audio");
		m_searchList.AddString(L"No matching settings");
	} else {
		for (const auto& row : rows) {
			CStringW cardTitle = row.title;
			CStringW cardSub = row.pageName;
			if (fmtCard) {
				const std::string tUtf8 = WideToUtf8(row.title);
				const std::string pUtf8 = WideToUtf8(row.pageName);
				const std::string dUtf8 = WideToUtf8(row.description);
				char outT[256] = {};
				char outS[256] = {};
				if (fmtCard(tUtf8.c_str(), pUtf8.c_str(), dUtf8.c_str(), 32, 42, outT, sizeof(outT), outS, sizeof(outS)) == 1) {
					cardTitle = Utf8ToWide(outT);
					cardSub = Utf8ToWide(outS);
				}
			}
			m_searchCardTitles.push_back(cardTitle);
			m_searchCardSubs.push_back(cardSub);
			m_searchList.AddString(cardTitle);
			m_searchPageIds.push_back(row.pageId);
			m_searchControlIds.push_back(row.controlId);
		}
		m_searchList.SetCurSel(0);
	}
	m_searchList.SetRedraw(TRUE);
	m_searchList.Invalidate();

	if (pTree) {
		pTree->ShowWindow(SW_HIDE);
	}
	m_searchList.ShowWindow(SW_SHOW);
}

void CPPageSheet::ActivateSearchResult(int sel, bool closeSearch)
{
	if (sel < 0 || static_cast<size_t>(sel) >= m_searchPageIds.size()) {
		return;
	}
	const UINT pageId = m_searchPageIds[static_cast<size_t>(sel)];
	if (pageId == 100u) {
		if (CWnd* pMain = AfxGetMainWnd()) {
			pMain->PostMessageW(WM_COMMAND, ID_FILE_OPENSTREAM);
		}
		EndDialog(IDCANCEL);
		return;
	}
	if (pageId < static_cast<UINT>(GetPageCount())) {
		SetActivePage(static_cast<int>(pageId));
		const UINT ctrlId = (static_cast<size_t>(sel) < m_searchControlIds.size())
			? m_searchControlIds[static_cast<size_t>(sel)]
			: 0u;
		if (closeSearch && ::IsWindow(m_searchEdit.GetSafeHwnd())) {
			m_searchEdit.SetWindowTextW(L"");
		}
		FocusActivePageControl(ctrlId);
	}
}

void CPPageSheet::OnEnChangeOptionsSearch()
{
	UpdateOptionsSearchResults();
}

void CPPageSheet::OnLbnSelChangeOptionsSearch()
{
	if (!::IsWindow(m_searchList.GetSafeHwnd())) {
		return;
	}
	const int sel = m_searchList.GetCurSel();
	if (sel >= 0 && static_cast<size_t>(sel) < m_searchPageIds.size()) {
		const UINT pageId = m_searchPageIds[static_cast<size_t>(sel)];
		if (pageId < static_cast<UINT>(GetPageCount())) {
			SetActivePage(static_cast<int>(pageId));
			m_searchList.SetFocus();
		}
	}
}

void CPPageSheet::OnLbnDblClkOptionsSearch()
{
	if (!::IsWindow(m_searchList.GetSafeHwnd())) {
		return;
	}
	ActivateSearchResult(m_searchList.GetCurSel(), true);
}

IMPLEMENT_DYNAMIC(CTreePropSheetTreeCtrl, CTreeCtrl)
CTreePropSheetTreeCtrl::CTreePropSheetTreeCtrl()
{
}

CTreePropSheetTreeCtrl::~CTreePropSheetTreeCtrl()
{
}

BEGIN_MESSAGE_MAP(CTreePropSheetTreeCtrl, CTreeCtrl)
END_MESSAGE_MAP()

BOOL CTreePropSheetTreeCtrl::PreCreateWindow(CREATESTRUCT& cs)
{
	cs.dwExStyle |= WS_EX_CLIENTEDGE;
	return __super::PreCreateWindow(cs);
}
