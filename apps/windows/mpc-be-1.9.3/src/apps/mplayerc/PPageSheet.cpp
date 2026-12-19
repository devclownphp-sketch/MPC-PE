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
			if (ExtractJsonUintField(obj, "page_id", pageId) && ExtractJsonStringField(obj, "title", titleUtf8)) {
				ExtractJsonStringField(obj, "page_name", pageUtf8);
				ExtractJsonUintField(obj, "control_id", controlId);
				OptionsSearchRow row;
				row.pageId = pageId;
				row.controlId = controlId;
				row.title = Utf8ToWide(titleUtf8);
				row.pageName = Utf8ToWide(pageUtf8);
				rows.push_back(std::move(row));
			}
			pos = close + 1;
		}
		return rows;
	}
}

// CPPageSheet

IMPLEMENT_DYNAMIC(CPPageSheet, CTreePropSheet)

CPPageSheet::CPPageSheet(LPCWSTR pszCaption, CWnd* pParentWnd, UINT idPage)
	: CTreePropSheet(pszCaption, pParentWnd, 0)
{
	int nWidth = 210;

	if (CDPI* pDpi = dynamic_cast<CDPI*>(AfxGetMainWnd())) {
		nWidth = pDpi->ScaleX(nWidth);
	} else {
		// this panel can be created without the main window.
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
	ON_EN_CHANGE(IDC_PE_OPTS_SEARCH_EDIT, OnEnChangeOptionsSearch)
	ON_LBN_SELCHANGE(IDC_PE_OPTS_SEARCH_LIST, OnLbnSelChangeOptionsSearch)
	ON_LBN_DBLCLK(IDC_PE_OPTS_SEARCH_LIST, OnLbnDblClkOptionsSearch)
END_MESSAGE_MAP()

BOOL CPPageSheet::OnInitDialog()
{
	// Tell the TreePropSheet page frame which palette to use before it paints.
	TreePropSheet::CPropPageFrameDefault::s_bDarkMode = DarkTheme::IsActive();
	TreePropSheet::CPropPageFrameDefault::s_clrFace   = DarkTheme::FaceColor();
	TreePropSheet::CPropPageFrameDefault::s_clrText   = DarkTheme::TextColor();

	// Enable per-process dark mode before the standard controls are created.
	DarkTheme::AllowDarkModeForApp();

	BOOL bResult = __super::OnInitDialog();

	if (CTreeCtrl* pTree = GetPageTreeControl()) {
		for (HTREEITEM node = pTree->GetRootItem(); node; node = pTree->GetNextSiblingItem(node)) {
			pTree->Expand(node, TVE_EXPAND);
		}
	}

	if (m_bLockPage) {
		GetPageTreeControl()->EnableWindow (FALSE);
	} else if (CTreeCtrl* pTree = GetPageTreeControl()) {
		CRect rcTree;
		pTree->GetWindowRect(&rcTree);
		ScreenToClient(&rcTree);
		int editHeight = 23;
		int gap = 5;
		if (CDPI* pDpi = dynamic_cast<CDPI*>(AfxGetMainWnd())) {
			editHeight = pDpi->ScaleY(editHeight);
			gap = pDpi->ScaleY(gap);
		}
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
				m_searchEdit.SetFont(GetFont());
				::SendMessageW(
					m_searchEdit.GetSafeHwnd(),
					EM_SETCUEBANNER,
					TRUE,
					reinterpret_cast<LPARAM>(L"Search settings... (pink, seek, hdr, yt-dlp)"));
			}
			CRect rcList(rcTree.left, rcTree.top + band, rcTree.right, rcTree.bottom);
			if (m_searchList.CreateEx(
				WS_EX_CLIENTEDGE,
				L"LISTBOX",
				L"",
				WS_CHILD | WS_TABSTOP | WS_VSCROLL | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT,
				rcList,
				this,
				IDC_PE_OPTS_SEARCH_LIST)) {
				m_searchList.SetFont(GetFont());
			}
		}
	}

	if (DarkTheme::IsActive()) {
		DarkTheme::EnableForWindow(GetSafeHwnd());
		DarkTheme::ApplyThemeToChildren(GetSafeHwnd());

		if (CTreeCtrl* pTree = GetPageTreeControl()) {
			pTree->SetBkColor(DarkTheme::FaceColor());
			pTree->SetTextColor(DarkTheme::TextColor());
			// Double-buffer the nav tree so it doesn't flicker during the live slider re-tint.
			pTree->SendMessage(TVM_SETEXTENDEDSTYLE, TVS_EX_DOUBLEBUFFER, TVS_EX_DOUBLEBUFFER);
		}
	}

	return bResult;
}

HBRUSH CPPageSheet::OnCtlColor(CDC* pDC, CWnd* pWnd, UINT nCtlColor)
{
	HBRUSH hbr = __super::OnCtlColor(pDC, pWnd, nCtlColor);

	if (HBRUSH hbrDark = DarkTheme::OnCtlColor(pDC, nCtlColor)) {
		return hbrDark;
	}

	return hbr;
}

BOOL CPPageSheet::OnEraseBkgnd(CDC* pDC)
{
	if (DarkTheme::IsActive()) {
		CRect rc;
		GetClientRect(rc);
		pDC->FillSolidRect(rc, DarkTheme::FaceColor());
		return TRUE;
	}

	return __super::OnEraseBkgnd(pDC);
}

void CPPageSheet::OnContextMenu(CWnd* /*pWnd*/, CPoint /*point*/)
{
}

BOOL CPPageSheet::PreTranslateMessage(MSG* pMsg)
{
	if (pMsg && pMsg->message == WM_KEYDOWN) {
		const HWND hFocus = ::GetFocus();
		const bool inEdit = (::IsWindow(m_searchEdit.GetSafeHwnd()) && hFocus == m_searchEdit.GetSafeHwnd());
		const bool inList = (::IsWindow(m_searchList.GetSafeHwnd()) && hFocus == m_searchList.GetSafeHwnd());
		if (inEdit || inList) {
			if (pMsg->wParam == VK_ESCAPE) {
				CStringW cur;
				if (::IsWindow(m_searchEdit.GetSafeHwnd())) {
					m_searchEdit.GetWindowTextW(cur);
				}
				if (!cur.IsEmpty()) {
					m_searchEdit.SetWindowTextW(L"");
					m_searchEdit.SetFocus();
					return TRUE;
				}
			} else if (pMsg->wParam == VK_DOWN && inEdit && ::IsWindow(m_searchList.GetSafeHwnd()) && m_searchList.IsWindowVisible()) {
				if (m_searchList.GetCount() > 0) {
					m_searchList.SetCurSel(0);
					m_searchList.SetFocus();
					return TRUE;
				}
			} else if (pMsg->wParam == VK_RETURN) {
				if (::IsWindow(m_searchList.GetSafeHwnd()) && m_searchList.IsWindowVisible() && !m_searchPageIds.empty()) {
					int sel = m_searchList.GetCurSel();
					if (sel < 0) {
						sel = 0;
					}
					ActivateSearchResult(sel, true);
					return TRUE;
				}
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
		m_searchList.ShowWindow(SW_HIDE);
		if (pTree) {
			pTree->ShowWindow(SW_SHOW);
		}
		return;
	}

	EnsurePeFfiLoaded();
	std::vector<OptionsSearchRow> rows;
	if (m_hPeFfi) {
		using PeSearchJsonFn = size_t(__cdecl*)(const char*, size_t, char*, size_t);
		auto fn = reinterpret_cast<PeSearchJsonFn>(::GetProcAddress(m_hPeFfi, "pe_search_options_json"));
		if (fn) {
			const std::string qUtf8 = WideToUtf8(query);
			std::vector<char> buf(16384, '\0');
			const size_t written = fn(qUtf8.c_str(), 24, buf.data(), buf.size());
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
	if (rows.empty()) {
		m_searchList.AddString(L"No matching settings");
	} else {
		for (const auto& row : rows) {
			CStringW label;
			if (!row.pageName.IsEmpty()) {
				label.Format(L"%s  [%s]", row.title.GetString(), row.pageName.GetString());
			} else {
				label = row.title;
			}
			m_searchList.AddString(label);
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
		if (ctrlId != 0u) {
			if (CPropertyPage* pPage = GetPage(static_cast<int>(pageId))) {
				if (::IsWindow(pPage->GetSafeHwnd())) {
					if (CWnd* pCtrl = pPage->GetDlgItem(static_cast<int>(ctrlId))) {
						pCtrl->SetFocus();
					}
				}
			}
		}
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

// CTreePropSheetTreeCtrl

IMPLEMENT_DYNAMIC(CTreePropSheetTreeCtrl, CTreeCtrl)
CTreePropSheetTreeCtrl::CTreePropSheetTreeCtrl()
{
}

CTreePropSheetTreeCtrl::~CTreePropSheetTreeCtrl()
{
}

BEGIN_MESSAGE_MAP(CTreePropSheetTreeCtrl, CTreeCtrl)
END_MESSAGE_MAP()

// CTreePropSheetTreeCtrl message handlers

BOOL CTreePropSheetTreeCtrl::PreCreateWindow(CREATESTRUCT& cs)
{
	cs.dwExStyle |= WS_EX_CLIENTEDGE;
	//cs.style &= ~TVS_LINESATROOT;

	return __super::PreCreateWindow(cs);
}
