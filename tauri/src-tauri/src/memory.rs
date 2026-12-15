//! Medusa — memória dos processos da própria Medusa (para o log "Memória (MB, ws/privada)").
//!
//! O Electron media tudo sozinho (getAppMetrics). Na versão Tauri o Node só enxerga a si mesmo, então
//! o Medusa.exe mede: ele próprio, o node.exe, os processos do WebView2 e os auxiliares conhecidos
//! (rclone, ludusavi, aria2…), todos descendentes deste processo. Jogos abertos pela Medusa também são
//! descendentes, mas ficam de fora (não são consumo da Medusa).

use serde_json::{json, Value};

/// (pid, pid do pai, nome do executável em minúsculas)
#[cfg(windows)]
fn snapshot() -> Vec<(u32, u32, String)> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    let mut out = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return out;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut entry);
        while ok != 0 {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase();
            out.push((entry.th32ProcessID, entry.th32ParentProcessID, name));
            ok = Process32NextW(snap, &mut entry);
        }
        CloseHandle(snap);
    }
    out
}

/// (working set, memória privada) em KB.
#[cfg(windows)]
fn memory_of(pid: u32) -> Option<(u64, u64)> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ};
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut counters: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
        counters.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        let ok = K32GetProcessMemoryInfo(
            handle,
            &mut counters as *mut PROCESS_MEMORY_COUNTERS_EX as *mut PROCESS_MEMORY_COUNTERS,
            counters.cb,
        );
        CloseHandle(handle);
        if ok == 0 {
            return None;
        }
        Some(((counters.WorkingSetSize / 1024) as u64, (counters.PrivateUsage / 1024) as u64))
    }
}

fn kind_of(name: &str) -> Option<&'static str> {
    match name {
        "medusa.exe" => Some("Host"),
        "node.exe" => Some("Node"),
        "msedgewebview2.exe" => Some("WebView2"),
        "rclone.exe" | "ludusavi.exe" | "medusa-downloads.exe" | "aria2c.exe" | "hydra-python-rpc.exe" | "7z.exe" | "7za.exe" | "unrar.exe" => Some("Auxiliar"),
        _ => None,
    }
}

/// Processos da Medusa: [{ pid, type, name, memory: { workingSetSize, privateBytes } }] (KB, como o Electron).
pub fn metrics() -> Value {
    #[cfg(windows)]
    {
        let me = std::process::id();
        let all = snapshot();
        // Descendentes deste processo (o WebView2 é filho do Medusa.exe; o node também).
        let mut family = vec![me];
        let mut changed = true;
        while changed {
            changed = false;
            for (pid, parent, _) in &all {
                if family.contains(parent) && !family.contains(pid) && *pid != 0 {
                    family.push(*pid);
                    changed = true;
                }
            }
        }
        let mut list = Vec::new();
        for (pid, _, name) in &all {
            if !family.contains(pid) {
                continue;
            }
            // Só processos da Medusa: jogos e programas abertos por ela não entram na conta.
            let Some(kind) = kind_of(name) else { continue };
            if let Some((ws, private)) = memory_of(*pid) {
                list.push(json!({
                    "pid": pid,
                    "type": kind,
                    "name": name,
                    "memory": { "workingSetSize": ws, "peakWorkingSetSize": ws, "privateBytes": private }
                }));
            }
        }
        return Value::Array(list);
    }
    #[cfg(not(windows))]
    {
        Value::Array(vec![])
    }
}
