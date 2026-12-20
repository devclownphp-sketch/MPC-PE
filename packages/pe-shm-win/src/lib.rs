#[cfg(windows)]
mod win_impl {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};

    use pe_shm_bridge::{
        OFF_FLAGS, OFF_REQ_LEN, OFF_REQ_OFFSET, OFF_REQ_SEQ, OFF_RESP_LEN, OFF_RESP_SEQ,
        OFF_RESP_STATUS, OFF_SERVED_BYTES, OFF_SERVED_REQUESTS, OFF_WINDOW_LEN, OFF_WINDOW_OFFSET,
        SHM_FLAG_CLOSED, SHM_FLAG_READY, SHM_HEADER_BYTES, SHM_STATUS_CLOSED, SHM_STATUS_EOF,
        SHM_STATUS_ERR_IO, SHM_STATUS_ERR_RANGE, SHM_STATUS_OK, ShmChannelNames, ShmError,
        ShmHeader, clamp_slab_capacity, shm_names_for_token, total_mapping_bytes,
    };
    use windows_sys::Win32::Foundation::{
        CloseHandle, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0, WAIT_TIMEOUT,
    };
    use windows_sys::Win32::System::Memory::{
        CreateFileMappingW, FILE_MAP_ALL_ACCESS, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile,
        OpenFileMappingW, PAGE_READWRITE, UnmapViewOfFile,
    };
    use windows_sys::Win32::System::Threading::{
        CreateEventW, EVENT_MODIFY_STATE, OpenEventW, ResetEvent, SYNCHRONIZATION_SYNCHRONIZE,
        SetEvent, WaitForMultipleObjects, WaitForSingleObject,
    };

    fn to_wide_nul(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    struct StopTarget {
        stop_event: HANDLE,
        ack_event: HANDLE,
        view: *mut u8,
        alive: bool,
    }

    unsafe impl Send for StopTarget {}

    pub struct WinShmServer {
        names: ShmChannelNames,
        mapping: HANDLE,
        view: *mut u8,
        total_bytes: usize,
        slab_capacity: usize,
        total_size: u64,
        req_event: HANDLE,
        ack_event: HANDLE,
        stop_event: HANDLE,
        stop_target: Arc<Mutex<StopTarget>>,
    }

    unsafe impl Send for WinShmServer {}

    impl WinShmServer {
        pub fn create(
            token: &str,
            total_size: u64,
            slab_capacity: usize,
            seekable: bool,
        ) -> Result<Self, ShmError> {
            let names = shm_names_for_token(token)?;
            let cap = clamp_slab_capacity(slab_capacity);
            let total_bytes = total_mapping_bytes(cap);
            let map_w = to_wide_nul(&names.mapping);
            let req_w = to_wide_nul(&names.req_event);
            let ack_w = to_wide_nul(&names.ack_event);

            let mapping = unsafe {
                CreateFileMappingW(
                    INVALID_HANDLE_VALUE,
                    ptr::null(),
                    PAGE_READWRITE,
                    ((total_bytes as u64) >> 32) as u32,
                    (total_bytes & 0xFFFF_FFFF) as u32,
                    map_w.as_ptr(),
                )
            };
            if mapping.is_null() {
                return Err(ShmError::OutOfBounds);
            }

            let view_addr =
                unsafe { MapViewOfFile(mapping, FILE_MAP_ALL_ACCESS, 0, 0, total_bytes) };
            let view = view_addr.Value as *mut u8;
            if view.is_null() {
                unsafe {
                    CloseHandle(mapping);
                }
                return Err(ShmError::OutOfBounds);
            }

            let req_event = unsafe { CreateEventW(ptr::null(), 0, 0, req_w.as_ptr()) };
            let ack_event = unsafe { CreateEventW(ptr::null(), 0, 0, ack_w.as_ptr()) };
            let stop_event = unsafe { CreateEventW(ptr::null(), 1, 0, ptr::null()) };
            if req_event.is_null() || ack_event.is_null() || stop_event.is_null() {
                if !req_event.is_null() {
                    unsafe { CloseHandle(req_event) };
                }
                if !ack_event.is_null() {
                    unsafe { CloseHandle(ack_event) };
                }
                if !stop_event.is_null() {
                    unsafe { CloseHandle(stop_event) };
                }
                unsafe {
                    UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
                        Value: view as *mut _,
                    });
                    CloseHandle(mapping);
                }
                return Err(ShmError::OutOfBounds);
            }

            unsafe {
                ptr::write_bytes(view, 0, SHM_HEADER_BYTES);
            }
            let hdr = ShmHeader::new(total_size, cap, seekable);
            let hdr_slice = unsafe { std::slice::from_raw_parts_mut(view, SHM_HEADER_BYTES) };
            hdr.encode_into(hdr_slice)?;

            let stop_target = Arc::new(Mutex::new(StopTarget {
                stop_event,
                ack_event,
                view,
                alive: true,
            }));

            Ok(Self {
                names,
                mapping,
                view,
                total_bytes,
                slab_capacity: cap,
                total_size,
                req_event,
                ack_event,
                stop_event,
                stop_target,
            })
        }

        pub fn names(&self) -> &ShmChannelNames {
            &self.names
        }

        pub fn stop_handle(&self) -> WinShmStopSignal {
            WinShmStopSignal {
                target: Arc::clone(&self.stop_target),
            }
        }

        pub fn serve_next<F>(&mut self, timeout_ms: u32, mut reader: F) -> Result<bool, ShmError>
        where
            F: FnMut(u64, &mut [u8]) -> Result<usize, ShmError>,
        {
            let handles = [self.req_event, self.stop_event];
            let wait = unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, timeout_ms) };
            if wait == WAIT_TIMEOUT {
                return Ok(false);
            }
            if wait != WAIT_OBJECT_0 {
                return Err(ShmError::Closed);
            }

            let req_seq = self.atomic_u32(OFF_REQ_SEQ).load(Ordering::Acquire);
            let resp_seq = self.atomic_u32(OFF_RESP_SEQ).load(Ordering::Relaxed);
            if req_seq == resp_seq {
                return Ok(false);
            }

            let req_offset = self.read_u64(OFF_REQ_OFFSET);
            let req_len = self.read_u32(OFF_REQ_LEN);

            let hdr = ShmHeader::new(self.total_size, self.slab_capacity, true);
            let (status, written) = match hdr.compute_fill_len(req_offset, req_len) {
                Err(_) => (SHM_STATUS_ERR_RANGE, 0usize),
                Ok(0) => (SHM_STATUS_EOF, 0usize),
                Ok(fill_len) => {
                    let slab = unsafe {
                        std::slice::from_raw_parts_mut(
                            self.view.add(SHM_HEADER_BYTES),
                            fill_len.min(self.slab_capacity),
                        )
                    };
                    match reader(req_offset, slab) {
                        Ok(0) => (SHM_STATUS_EOF, 0usize),
                        Ok(n) => (SHM_STATUS_OK, n.min(slab.len())),
                        Err(ShmError::Closed) => (SHM_STATUS_CLOSED, 0usize),
                        Err(_) => (SHM_STATUS_ERR_IO, 0usize),
                    }
                }
            };

            self.write_u32(OFF_RESP_STATUS, status);
            self.write_u32(OFF_RESP_LEN, written as u32);
            if status == SHM_STATUS_OK {
                self.write_u64(OFF_WINDOW_OFFSET, req_offset);
                self.write_u32(OFF_WINDOW_LEN, written as u32);
                let prev_reqs = self.read_u32(OFF_SERVED_REQUESTS);
                let prev_bytes = self.read_u64(OFF_SERVED_BYTES);
                self.write_u32(OFF_SERVED_REQUESTS, prev_reqs.wrapping_add(1));
                self.write_u64(OFF_SERVED_BYTES, prev_bytes.saturating_add(written as u64));
            }
            self.atomic_u32(OFF_RESP_SEQ)
                .store(req_seq, Ordering::Release);
            unsafe {
                SetEvent(self.ack_event);
            }
            Ok(true)
        }

        pub fn mark_closed(&mut self) {
            let cur = self.atomic_u32(OFF_FLAGS).load(Ordering::Acquire);
            self.atomic_u32(OFF_FLAGS)
                .store(cur | SHM_FLAG_CLOSED, Ordering::Release);
            self.write_u32(OFF_RESP_STATUS, SHM_STATUS_CLOSED);
            unsafe {
                SetEvent(self.stop_event);
                SetEvent(self.ack_event);
            }
        }

        fn atomic_u32(&self, off: usize) -> &AtomicU32 {
            unsafe { &*(self.view.add(off) as *const AtomicU32) }
        }

        fn read_u32(&self, off: usize) -> u32 {
            let mut b = [0u8; 4];
            unsafe {
                ptr::copy_nonoverlapping(self.view.add(off), b.as_mut_ptr(), 4);
            }
            u32::from_le_bytes(b)
        }

        fn read_u64(&self, off: usize) -> u64 {
            let mut b = [0u8; 8];
            unsafe {
                ptr::copy_nonoverlapping(self.view.add(off), b.as_mut_ptr(), 8);
            }
            u64::from_le_bytes(b)
        }

        fn write_u32(&self, off: usize, v: u32) {
            let b = v.to_le_bytes();
            unsafe {
                ptr::copy_nonoverlapping(b.as_ptr(), self.view.add(off), 4);
            }
        }

        fn write_u64(&self, off: usize, v: u64) {
            let b = v.to_le_bytes();
            unsafe {
                ptr::copy_nonoverlapping(b.as_ptr(), self.view.add(off), 8);
            }
        }
    }

    impl Drop for WinShmServer {
        fn drop(&mut self) {
            self.mark_closed();
            let stop_target = Arc::clone(&self.stop_target);
            let mut guard = stop_target.lock().unwrap_or_else(|e| e.into_inner());
            guard.alive = false;
            let _ = self.total_bytes;
            unsafe {
                UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
                    Value: self.view as *mut _,
                });
                CloseHandle(self.req_event);
                CloseHandle(self.ack_event);
                CloseHandle(self.stop_event);
                CloseHandle(self.mapping);
            }
            drop(guard);
        }
    }

    #[derive(Clone)]
    pub struct WinShmStopSignal {
        target: Arc<Mutex<StopTarget>>,
    }

    impl WinShmStopSignal {
        pub fn signal_stop(&self) {
            let guard = self.target.lock().unwrap_or_else(|e| e.into_inner());
            if !guard.alive {
                return;
            }
            unsafe {
                let flags_ptr = guard.view.add(OFF_FLAGS) as *const AtomicU32;
                let cur = (*flags_ptr).load(Ordering::Acquire);
                (*flags_ptr).store(cur | SHM_FLAG_CLOSED, Ordering::Release);
                SetEvent(guard.stop_event);
                SetEvent(guard.ack_event);
            }
        }
    }

    pub struct WinShmClient {
        mapping: HANDLE,
        view: *mut u8,
        slab_capacity: usize,
        total_size: u64,
        req_event: HANDLE,
        ack_event: HANDLE,
        next_seq: u32,
    }

    unsafe impl Send for WinShmClient {}

    impl WinShmClient {
        pub fn open(token: &str) -> Result<Self, ShmError> {
            let names = shm_names_for_token(token)?;
            let map_w = to_wide_nul(&names.mapping);
            let req_w = to_wide_nul(&names.req_event);
            let ack_w = to_wide_nul(&names.ack_event);

            let mapping = unsafe { OpenFileMappingW(FILE_MAP_ALL_ACCESS, 0, map_w.as_ptr()) };
            if mapping.is_null() {
                return Err(ShmError::Closed);
            }

            let hdr_view_addr =
                unsafe { MapViewOfFile(mapping, FILE_MAP_ALL_ACCESS, 0, 0, SHM_HEADER_BYTES) };
            let hdr_ptr = hdr_view_addr.Value as *mut u8;
            if hdr_ptr.is_null() {
                unsafe { CloseHandle(mapping) };
                return Err(ShmError::Closed);
            }
            let hdr_slice = unsafe { std::slice::from_raw_parts(hdr_ptr, SHM_HEADER_BYTES) };
            let hdr = ShmHeader::decode_from(hdr_slice);
            unsafe {
                UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
                    Value: hdr_ptr as *mut _,
                });
            }
            let hdr = match hdr {
                Ok(h) => h,
                Err(e) => {
                    unsafe { CloseHandle(mapping) };
                    return Err(e);
                }
            };

            let slab_capacity = hdr.slab_capacity as usize;
            let total_bytes = total_mapping_bytes(slab_capacity);
            let view_addr =
                unsafe { MapViewOfFile(mapping, FILE_MAP_ALL_ACCESS, 0, 0, total_bytes) };
            let view = view_addr.Value as *mut u8;
            if view.is_null() {
                unsafe { CloseHandle(mapping) };
                return Err(ShmError::Closed);
            }

            let access = EVENT_MODIFY_STATE | SYNCHRONIZATION_SYNCHRONIZE;
            let req_event = unsafe { OpenEventW(access, 0, req_w.as_ptr()) };
            let ack_event = unsafe { OpenEventW(access, 0, ack_w.as_ptr()) };
            if req_event.is_null() || ack_event.is_null() {
                if !req_event.is_null() {
                    unsafe { CloseHandle(req_event) };
                }
                if !ack_event.is_null() {
                    unsafe { CloseHandle(ack_event) };
                }
                unsafe {
                    UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
                        Value: view as *mut _,
                    });
                    CloseHandle(mapping);
                }
                return Err(ShmError::Closed);
            }

            Ok(Self {
                mapping,
                view,
                slab_capacity,
                total_size: hdr.total_size,
                req_event,
                ack_event,
                next_seq: hdr.req_seq,
            })
        }

        pub fn total_size(&self) -> u64 {
            self.total_size
        }

        pub fn read_at(
            &mut self,
            offset: u64,
            dst: &mut [u8],
            timeout_ms: u32,
        ) -> Result<(usize, bool), ShmError> {
            if dst.is_empty() || offset >= self.total_size {
                return Ok((0, true));
            }
            let flags = self.atomic_u32(OFF_FLAGS).load(Ordering::Acquire);
            if (flags & SHM_FLAG_CLOSED) != 0 || (flags & SHM_FLAG_READY) == 0 {
                return Err(ShmError::Closed);
            }
            let max_n = ((self.total_size - offset).min(dst.len() as u64)) as usize;
            let req_seq = self.atomic_u32(OFF_REQ_SEQ).load(Ordering::Acquire);
            let resp_seq = self.atomic_u32(OFF_RESP_SEQ).load(Ordering::Acquire);
            if req_seq == resp_seq {
                let win_off = self.read_u64(OFF_WINDOW_OFFSET);
                let win_len = self.read_u32(OFF_WINDOW_LEN) as usize;
                if win_len > 0 && win_len <= self.slab_capacity {
                    let win_end = win_off.saturating_add(win_len as u64);
                    if offset >= win_off && offset.saturating_add(max_n as u64) <= win_end {
                        let rel = (offset - win_off) as usize;
                        unsafe {
                            ptr::copy_nonoverlapping(
                                self.view.add(SHM_HEADER_BYTES + rel),
                                dst.as_mut_ptr(),
                                max_n,
                            );
                        }
                        return Ok((max_n, true));
                    }
                }
            }

            let mut copied = 0usize;
            while copied < max_n {
                let chunk_off = offset + (copied as u64);
                let chunk_len = (max_n - copied).min(self.slab_capacity);
                let deadline =
                    std::time::Instant::now() + std::time::Duration::from_millis(timeout_ms as u64);
                let prev_req = self.atomic_u32(OFF_REQ_SEQ).load(Ordering::Acquire);
                while self.atomic_u32(OFF_RESP_SEQ).load(Ordering::Acquire) != prev_req {
                    let cur_flags = self.atomic_u32(OFF_FLAGS).load(Ordering::Acquire);
                    if (cur_flags & SHM_FLAG_CLOSED) != 0 {
                        return Err(ShmError::Closed);
                    }
                    let rem = deadline
                        .saturating_duration_since(std::time::Instant::now())
                        .as_millis() as u32;
                    if rem == 0 {
                        return Err(ShmError::Closed);
                    }
                    let _ = unsafe { WaitForSingleObject(self.ack_event, rem.min(25)) };
                }
                self.next_seq = prev_req.wrapping_add(1);
                if self.next_seq == 0 {
                    self.next_seq = 1;
                }
                unsafe {
                    ResetEvent(self.ack_event);
                }
                self.write_u64(OFF_REQ_OFFSET, chunk_off);
                self.write_u32(OFF_REQ_LEN, chunk_len as u32);
                self.atomic_u32(OFF_REQ_SEQ)
                    .store(self.next_seq, Ordering::Release);
                unsafe {
                    SetEvent(self.req_event);
                }

                loop {
                    let cur_flags = self.atomic_u32(OFF_FLAGS).load(Ordering::Acquire);
                    if (cur_flags & SHM_FLAG_CLOSED) != 0 {
                        return Err(ShmError::Closed);
                    }
                    let got_seq = self.atomic_u32(OFF_RESP_SEQ).load(Ordering::Acquire);
                    if got_seq == self.next_seq {
                        break;
                    }
                    let rem = deadline
                        .saturating_duration_since(std::time::Instant::now())
                        .as_millis() as u32;
                    if rem == 0 {
                        return Err(ShmError::Closed);
                    }
                    let wait = unsafe { WaitForSingleObject(self.ack_event, rem.min(50)) };
                    if wait != WAIT_OBJECT_0 && wait != WAIT_TIMEOUT {
                        return Err(ShmError::Closed);
                    }
                }
                let status = self.read_u32(OFF_RESP_STATUS);
                if status == SHM_STATUS_CLOSED {
                    return Err(ShmError::Closed);
                }
                if status == SHM_STATUS_EOF {
                    break;
                }
                if status != SHM_STATUS_OK {
                    return Err(ShmError::OutOfBounds);
                }
                let resp_len = (self.read_u32(OFF_RESP_LEN) as usize).min(self.slab_capacity);
                let take = resp_len.min(chunk_len);
                if take == 0 {
                    break;
                }
                unsafe {
                    ptr::copy_nonoverlapping(
                        self.view.add(SHM_HEADER_BYTES),
                        dst.as_mut_ptr().add(copied),
                        take,
                    );
                }
                copied += take;
            }
            Ok((copied, false))
        }

        fn atomic_u32(&self, off: usize) -> &AtomicU32 {
            unsafe { &*(self.view.add(off) as *const AtomicU32) }
        }

        fn read_u32(&self, off: usize) -> u32 {
            let mut b = [0u8; 4];
            unsafe {
                ptr::copy_nonoverlapping(self.view.add(off), b.as_mut_ptr(), 4);
            }
            u32::from_le_bytes(b)
        }

        fn read_u64(&self, off: usize) -> u64 {
            let mut b = [0u8; 8];
            unsafe {
                ptr::copy_nonoverlapping(self.view.add(off), b.as_mut_ptr(), 8);
            }
            u64::from_le_bytes(b)
        }

        fn write_u32(&self, off: usize, v: u32) {
            let b = v.to_le_bytes();
            unsafe {
                ptr::copy_nonoverlapping(b.as_ptr(), self.view.add(off), 4);
            }
        }

        fn write_u64(&self, off: usize, v: u64) {
            let b = v.to_le_bytes();
            unsafe {
                ptr::copy_nonoverlapping(b.as_ptr(), self.view.add(off), 8);
            }
        }
    }

    impl Drop for WinShmClient {
        fn drop(&mut self) {
            unsafe {
                UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
                    Value: self.view as *mut _,
                });
                CloseHandle(self.req_event);
                CloseHandle(self.ack_event);
                CloseHandle(self.mapping);
            }
        }
    }
}

#[cfg(windows)]
pub use win_impl::{WinShmClient, WinShmServer, WinShmStopSignal};
