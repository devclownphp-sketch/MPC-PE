/*
 * (C) 2003-2006 Gabest
 * (C) 2006-2024 see Authors.txt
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
#include "AsyncReader.h"
#include "DSUtil/UrlParser.h"

//
// CAsyncFileReader
//

CAsyncFileReader::CAsyncFileReader(CString fn, HRESULT& hr, BOOL bSupportURL)
	: CUnknown(L"CAsyncFileReader", nullptr, &hr)
	, m_bSupportURL(bSupportURL)
{
	hr = Open(fn) ? S_OK : E_FAIL;
}

CAsyncFileReader::CAsyncFileReader(CHdmvClipInfo::CPlaylist& Items, HRESULT& hr)
	: CUnknown(L"CAsyncFileReader", nullptr, &hr)
{
	hr = OpenFiles(Items) ? S_OK : E_FAIL;
}

CAsyncFileReader::~CAsyncFileReader()
{
	CloseShm();
}

void CAsyncFileReader::CloseShm()
{
	CAutoLock lock(&m_csShm);
	if (m_pShmView) {
		::UnmapViewOfFile(m_pShmView);
		m_pShmView = nullptr;
	}
	if (m_hShmReqEvent) {
		::CloseHandle(m_hShmReqEvent);
		m_hShmReqEvent = nullptr;
	}
	if (m_hShmAckEvent) {
		::CloseHandle(m_hShmAckEvent);
		m_hShmAckEvent = nullptr;
	}
	if (m_hShmMutex) {
		::CloseHandle(m_hShmMutex);
		m_hShmMutex = nullptr;
	}
	if (m_hShmMap) {
		::CloseHandle(m_hShmMap);
		m_hShmMap = nullptr;
	}
	m_dwShmSlabCap = 0;
	m_dwShmNextSeq = 0;
}

BOOL CAsyncFileReader::TryOpenShmFromLoopbackUrl(LPCWSTR lpszFileName)
{
	if (!lpszFileName) {
		return FALSE;
	}
	const CStringW url(lpszFileName);
	if (url.Left(17).CompareNoCase(L"http://127.0.0.1:") != 0) {
		return FALSE;
	}
	const int pathStart = url.Find(L"/s/", 17);
	if (pathStart < 0) {
		return FALSE;
	}
	const int tokStart = pathStart + 3;
	int tokEnd = url.Find(L'/', tokStart);
	if (tokEnd < 0) {
		tokEnd = url.GetLength();
	}
	CStringW tok = url.Mid(tokStart, tokEnd - tokStart);
	if (tok.GetLength() < 32 || tok.GetLength() > 64) {
		return FALSE;
	}
	for (int i = 0; i < tok.GetLength(); ++i) {
		const wchar_t c = tok[i];
		const bool hex = (c >= L'0' && c <= L'9') || (c >= L'a' && c <= L'f') || (c >= L'A' && c <= L'F');
		if (!hex) {
			return FALSE;
		}
	}
	CStringW prefix = tok.Left(32);
	prefix.MakeLower();

	CStringW mapName, reqName, ackName, mtxName;
	mapName.Format(L"Local\\MPCPE_SHM_%s", prefix.GetString());
	reqName.Format(L"Local\\MPCPE_SHM_%s_REQ", prefix.GetString());
	ackName.Format(L"Local\\MPCPE_SHM_%s_ACK", prefix.GetString());
	mtxName.Format(L"Local\\MPCPE_SHM_%s_MTX", prefix.GetString());

	HANDLE hMap = ::OpenFileMappingW(FILE_MAP_ALL_ACCESS, FALSE, mapName);
	if (!hMap) {
		return FALSE;
	}
	BYTE* pHdr = static_cast<BYTE*>(::MapViewOfFile(hMap, FILE_MAP_ALL_ACCESS, 0, 0, 4096));
	if (!pHdr) {
		::CloseHandle(hMap);
		return FALSE;
	}
	const bool magicOk = (memcmp(pHdr, "MPCPESHM", 8) == 0);
	DWORD version = 0, flags = 0, slabCap = 0, initSeq = 0;
	ULONGLONG totalSize = 0;
	if (magicOk) {
		memcpy(&version, pHdr + 8, 4);
		memcpy(&flags, pHdr + 12, 4);
		memcpy(&totalSize, pHdr + 16, 8);
		memcpy(&slabCap, pHdr + 24, 4);
		memcpy(&initSeq, pHdr + 28, 4);
	}
	::UnmapViewOfFile(pHdr);

	if (!magicOk || version != 1 || (flags & 1U) == 0 || (flags & 2U) != 0 || totalSize == 0
		|| slabCap < 65536 || slabCap > (16U * 1024U * 1024U)) {
		::CloseHandle(hMap);
		return FALSE;
	}

	const SIZE_T totalMapBytes = static_cast<SIZE_T>(4096) + static_cast<SIZE_T>(slabCap);
	BYTE* pView = static_cast<BYTE*>(::MapViewOfFile(hMap, FILE_MAP_ALL_ACCESS, 0, 0, totalMapBytes));
	if (!pView) {
		::CloseHandle(hMap);
		return FALSE;
	}

	HANDLE hReq = ::OpenEventW(EVENT_MODIFY_STATE | SYNCHRONIZE, FALSE, reqName);
	HANDLE hAck = ::OpenEventW(EVENT_MODIFY_STATE | SYNCHRONIZE, FALSE, ackName);
	HANDLE hMtx = ::CreateMutexW(nullptr, FALSE, mtxName);
	if (!hReq || !hAck || !hMtx) {
		if (hReq) ::CloseHandle(hReq);
		if (hAck) ::CloseHandle(hAck);
		if (hMtx) ::CloseHandle(hMtx);
		::UnmapViewOfFile(pView);
		::CloseHandle(hMap);
		return FALSE;
	}

	CAutoLock lock(&m_csShm);
	m_hShmMap = hMap;
	m_pShmView = pView;
	m_hShmReqEvent = hReq;
	m_hShmAckEvent = hAck;
	m_hShmMutex = hMtx;
	m_dwShmSlabCap = slabCap;
	m_dwShmNextSeq = initSeq;
	m_total = totalSize;
	m_url = lpszFileName;
	m_sourcetype = SourceType::SHM;
	return TRUE;
}

HRESULT CAsyncFileReader::ShmSyncRead(LONGLONG llPosition, LONG lLength, BYTE* pBuffer)
{
	if (!pBuffer || llPosition < 0 || lLength < 0) {
		return E_INVALIDARG;
	}
	if (lLength == 0) {
		return S_OK;
	}
	CAutoLock lock(&m_csShm);
	if (!m_pShmView || m_dwShmSlabCap == 0 || !m_hShmMutex) {
		return E_FAIL;
	}
	const DWORD mtxWait = ::WaitForSingleObject(m_hShmMutex, 15000);
	if (mtxWait != WAIT_OBJECT_0 && mtxWait != WAIT_ABANDONED) {
		return E_FAIL;
	}
	struct ShmMutexGuard {
		HANDLE h;
		~ShmMutexGuard() { ::ReleaseMutex(h); }
	} mtxGuard{ m_hShmMutex };
	const ULONGLONG reqPos = static_cast<ULONGLONG>(llPosition);
	const ULONGLONG reqTotal = static_cast<ULONGLONG>(lLength);
	if (reqPos + reqTotal > m_total) {
		return E_FAIL;
	}

	const LONG flags = ::InterlockedCompareExchange(reinterpret_cast<volatile LONG*>(m_pShmView + 12), 0, 0);
	if ((flags & 2) != 0 || (flags & 1) == 0) {
		return E_FAIL;
	}

	const LONG curReqSeq = ::InterlockedCompareExchange(reinterpret_cast<volatile LONG*>(m_pShmView + 28), 0, 0);
	const LONG curRespSeq = ::InterlockedCompareExchange(reinterpret_cast<volatile LONG*>(m_pShmView + 32), 0, 0);
	m_dwShmNextSeq = static_cast<DWORD>(curReqSeq);
	if (curReqSeq == curRespSeq) {
		ULONGLONG winOff = 0;
		DWORD winLen = 0;
		memcpy(&winOff, m_pShmView + 56, 8);
		memcpy(&winLen, m_pShmView + 64, 4);
		if (winLen > 0 && winLen <= m_dwShmSlabCap && reqPos >= winOff && (reqPos + reqTotal) <= (winOff + winLen)) {
			const SIZE_T rel = static_cast<SIZE_T>(reqPos - winOff);
			memcpy(pBuffer, m_pShmView + 4096 + rel, static_cast<SIZE_T>(lLength));
			m_pos = llPosition + lLength;
			return S_OK;
		}
	}

	ULONGLONG copied = 0;
	while (copied < reqTotal) {
		const ULONGLONG chunkOff = reqPos + copied;
		const DWORD chunkLen = static_cast<DWORD>(std::min<ULONGLONG>(reqTotal - copied, m_dwShmSlabCap));
		const ULONGLONG deadline = ::GetTickCount64() + 30000ULL;

		DWORD settleReq = static_cast<DWORD>(::InterlockedCompareExchange(reinterpret_cast<volatile LONG*>(m_pShmView + 28), 0, 0));
		while (static_cast<DWORD>(::InterlockedCompareExchange(reinterpret_cast<volatile LONG*>(m_pShmView + 32), 0, 0)) != settleReq) {
			const LONG curFlags = ::InterlockedCompareExchange(reinterpret_cast<volatile LONG*>(m_pShmView + 12), 0, 0);
			if ((curFlags & 2) != 0 || (curFlags & 1) == 0) {
				return E_FAIL;
			}
			const ULONGLONG now = ::GetTickCount64();
			if (now >= deadline) {
				return E_FAIL;
			}
			const DWORD stepMs = static_cast<DWORD>(std::min<ULONGLONG>(deadline - now, 25ULL));
			if (m_hBreakEvent) {
				HANDLE settleHandles[2] = { m_hShmAckEvent, m_hBreakEvent };
				const DWORD w = ::WaitForMultipleObjects(2, settleHandles, FALSE, stepMs);
				if (w == WAIT_OBJECT_0 + 1) {
					return E_ABORT;
				}
			} else {
				::WaitForSingleObject(m_hShmAckEvent, stepMs);
			}
		}

		m_dwShmNextSeq = settleReq + 1U;
		if (m_dwShmNextSeq == 0) {
			m_dwShmNextSeq = 1;
		}
		::ResetEvent(m_hShmAckEvent);
		memcpy(m_pShmView + 40, &chunkOff, 8);
		memcpy(m_pShmView + 48, &chunkLen, 4);
		MemoryBarrier();
		::InterlockedExchange(reinterpret_cast<volatile LONG*>(m_pShmView + 28), static_cast<LONG>(m_dwShmNextSeq));
		::SetEvent(m_hShmReqEvent);

		for (;;) {
			const LONG curFlags = ::InterlockedCompareExchange(reinterpret_cast<volatile LONG*>(m_pShmView + 12), 0, 0);
			if ((curFlags & 2) != 0 || (curFlags & 1) == 0) {
				return E_FAIL;
			}
			const DWORD gotSeq = static_cast<DWORD>(::InterlockedCompareExchange(reinterpret_cast<volatile LONG*>(m_pShmView + 32), 0, 0));
			if (gotSeq == m_dwShmNextSeq) {
				break;
			}
			const ULONGLONG now = ::GetTickCount64();
			if (now >= deadline) {
				return E_FAIL;
			}
			const DWORD stepMs = static_cast<DWORD>(std::min<ULONGLONG>(deadline - now, 50ULL));
			DWORD waitRes = WAIT_FAILED;
			if (m_hBreakEvent) {
				HANDLE waitHandles[2] = { m_hShmAckEvent, m_hBreakEvent };
				waitRes = ::WaitForMultipleObjects(2, waitHandles, FALSE, stepMs);
				if (waitRes == WAIT_OBJECT_0 + 1) {
					return E_ABORT;
				}
			} else {
				waitRes = ::WaitForSingleObject(m_hShmAckEvent, stepMs);
			}
			if (waitRes != WAIT_OBJECT_0 && waitRes != WAIT_TIMEOUT) {
				return E_FAIL;
			}
		}

		DWORD respStatus = 0;
		DWORD respLen = 0;
		memcpy(&respStatus, m_pShmView + 36, 4);
		memcpy(&respLen, m_pShmView + 52, 4);
		if (respStatus != 0 || respLen == 0) {
			return E_FAIL;
		}
		const DWORD safeResp = std::min<DWORD>(respLen, m_dwShmSlabCap);
		const DWORD take = std::min<DWORD>(safeResp, chunkLen);
		if (take == 0) {
			return E_FAIL;
		}
		memcpy(pBuffer + copied, m_pShmView + 4096, take);
		copied += take;
	}
	m_pos = llPosition + lLength;
	return S_OK;
}

STDMETHODIMP CAsyncFileReader::NonDelegatingQueryInterface(REFIID riid, void** ppv)
{
	CheckPointer(ppv, E_POINTER);

	return
		QI(IAsyncReader)
		QI(ISyncReader)
		QI(IFileHandle)
		__super::NonDelegatingQueryInterface(riid, ppv);
}

BOOL CAsyncFileReader::Open(LPCWSTR lpszFileName)
{
	if (::PathIsURLW(lpszFileName)) {
		if (m_bSupportURL && TryOpenShmFromLoopbackUrl(lpszFileName)) {
			return TRUE;
		}
		CUrlParser urlParser;
		if (m_bSupportURL
				&& urlParser.Parse(lpszFileName)
				&& m_HTTPAsync.Connect(lpszFileName, http::connectTimeout) == S_OK) {
			const UINT64 ContentLength = m_HTTPAsync.GetLenght();
			if (ContentLength == 0) {
				return FALSE;
			}

			m_total = ContentLength;
			m_url = lpszFileName;
			m_sourcetype = SourceType::HTTP;

			return TRUE;
		}

		return FALSE;
	}

	return __super::Open(lpszFileName);
}

ULONGLONG CAsyncFileReader::GetLength()
{
	return m_total ? m_total : __super::GetLength();
}

// IAsyncReader

STDMETHODIMP CAsyncFileReader::SyncRead(LONGLONG llPosition, LONG lLength, BYTE* pBuffer)
{
	if ((ULONGLONG)llPosition + lLength > GetLength()) {
		return E_FAIL;
	}

	if (m_sourcetype == SourceType::SHM && m_pShmView) {
		return ShmSyncRead(llPosition, lLength, pBuffer);
	}

	if (m_url.GetLength()) {
		auto RetryOnError = [&] {
			const DWORD dwError = GetLastError();
			if (dwError == ERROR_INTERNET_CONNECTION_RESET
					|| dwError == ERROR_HTTP_INVALID_SERVER_RESPONSE) {
				if (S_OK == m_HTTPAsync.Seek(llPosition)) {
					return true;
				}
			}
			return false;
		};

		for (;;) {
			if (m_pos != llPosition) {
				if (llPosition > m_pos && (llPosition - m_pos) <= 64 * KILOBYTE) {
					static std::vector<BYTE> pBufferTmp(64 * KILOBYTE);
					const DWORD lenght = llPosition - m_pos;

					DWORD dwSizeRead = 0;
					HRESULT hr = m_HTTPAsync.Read(pBufferTmp.data(), lenght, dwSizeRead, http::readTimeout);
					if (hr != S_OK || dwSizeRead != lenght) {
						if (RetryOnError()) {
							continue;
						}
						return E_FAIL;
					}
				} else {
					HRESULT hr = m_HTTPAsync.Seek(llPosition);
#ifdef DEBUG_OR_LOG
					DLog(L"CAsyncFileReader::SyncRead() : do HTTP seeking from %I64d to %I64d, hr = 0x%08x", m_pos, llPosition, hr);
#endif
					if (hr != S_OK) {
						return hr;
					}
				}

				m_pos = llPosition;
			}

			DWORD dwSizeRead = 0;
			HRESULT hr = m_HTTPAsync.Read(pBuffer, lLength, dwSizeRead, http::readTimeout);
			if (hr != S_OK || dwSizeRead != lLength) {
				if (RetryOnError()) {
					continue;
				}
				return E_FAIL;
			}
			m_pos += dwSizeRead;

			return S_OK;
		}

		return E_FAIL;
	}

	try {
		if ((ULONGLONG)llPosition != Seek(llPosition, FILE_BEGIN)) {
			return E_FAIL;
		}
		DWORD dwError;
		UINT readed = Read(pBuffer, lLength, dwError);
		if (readed < (UINT)lLength || dwError != ERROR_SUCCESS) {
			return E_FAIL;
		}

		return S_OK;
	}
	catch (CFileException* e) {
		m_lOsError = e->m_lOsError;
		e->Delete();

		return E_FAIL;
	}
}

STDMETHODIMP CAsyncFileReader::Length(LONGLONG* pTotal, LONGLONG* pAvailable)
{
	const LONGLONG len = GetLength();

	if (pTotal) {
		*pTotal = len;
	}
	if (pAvailable) {
		*pAvailable = len;
	}
	return S_OK;
}
