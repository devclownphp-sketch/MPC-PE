#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <commctrl.h>
#include <shlobj.h>
#include <shlwapi.h>
#include <shobjidl.h>
#include <shellapi.h>
#include <cstdint>
#include <filesystem>
#include <fstream>
#include <string>
#include <thread>
#include <vector>

#ifndef PORTABLE_MODE
#define PORTABLE_MODE 1
#endif

namespace fs = std::filesystem;

static const wchar_t* kMediaExtensions[] = {
    L".mkv", L".mp4", L".m4v", L".mov", L".avi", L".webm", L".ts", L".m2ts",
    L".mts", L".flv", L".wmv", L".mpg", L".mpeg", L".vob", L".3gp", L".mxf",
    L".ogm", L".ogv", L".rmvb", L".rm", L".divx", L".mp3", L".flac", L".wav",
    L".m4a", L".aac", L".ogg", L".opus", L".wma", L".ac3", L".eac3", L".dts", L".mka"
};

enum ControlIds : int {
    IDC_WIZ_TITLE = 1001,
    IDC_WIZ_LINK = 1002,
    IDC_WIZ_SUB = 1003,
    IDC_WIZ_DIR_EDIT = 1004,
    IDC_WIZ_BROWSE = 1005,
    IDC_WIZ_CHK_PATH = 1006,
    IDC_WIZ_CHK_ASSOC = 1007,
    IDC_WIZ_CHK_SHORTCUTS = 1008,
    IDC_WIZ_CHK_FIXHKLM = 1009,
    IDC_WIZ_CHK_LAUNCH = 1010,
    IDC_WIZ_PROGRESS = 1011,
    IDC_WIZ_STATUS = 1012,
    IDC_WIZ_INSTALL = 1013,
    IDC_WIZ_CANCEL = 1014
};

constexpr UINT WM_APP_STATUS = WM_APP + 10;
constexpr UINT WM_APP_DONE = WM_APP + 11;

struct InstallOptions {
    fs::path targetDir;
    bool addToPath = true;
    bool registerAssoc = true;
    bool createShortcuts = (PORTABLE_MODE == 0);
    bool fixLegacyHklm = false;
    bool launchOnFinish = true;
    bool silent = false;
};

struct WizardState {
    HINSTANCE hInst = nullptr;
    HWND hWnd = nullptr;
    HFONT hFontTitle = nullptr;
    HFONT hFontUi = nullptr;
    HICON hIcon = nullptr;
    HBRUSH hBgBrush = nullptr;
    HBRUSH hCardBrush = nullptr;
    bool installing = false;
    bool finished = false;
    InstallOptions opts;
};

static WizardState g_wiz;

static bool SetRegValue(HKEY root, const std::wstring& subkey, const wchar_t* valueName, DWORD regType, const std::wstring& data)
{
    HKEY hKey = nullptr;
    if (RegCreateKeyExW(root, subkey.c_str(), 0, nullptr, REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, nullptr, &hKey, nullptr) != ERROR_SUCCESS) {
        return false;
    }
    DWORD bytes = static_cast<DWORD>((data.size() + 1) * sizeof(wchar_t));
    LSTATUS st = RegSetValueExW(hKey, valueName, 0, regType, reinterpret_cast<const BYTE*>(data.c_str()), bytes);
    RegCloseKey(hKey);
    return st == ERROR_SUCCESS;
}

static bool SetRegSz(HKEY root, const std::wstring& subkey, const wchar_t* valueName, const std::wstring& data)
{
    return SetRegValue(root, subkey, valueName, REG_SZ, data);
}

static bool SetRegNone(HKEY root, const std::wstring& subkey, const wchar_t* valueName)
{
    HKEY hKey = nullptr;
    if (RegCreateKeyExW(root, subkey.c_str(), 0, nullptr, REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, nullptr, &hKey, nullptr) != ERROR_SUCCESS) {
        return false;
    }
    LSTATUS st = RegSetValueExW(hKey, valueName, 0, REG_NONE, nullptr, 0);
    RegCloseKey(hKey);
    return st == ERROR_SUCCESS;
}

static bool ReadRegSz(HKEY root, const std::wstring& subkey, const wchar_t* valueName, std::wstring& outVal)
{
    HKEY hKey = nullptr;
    if (RegOpenKeyExW(root, subkey.c_str(), 0, KEY_QUERY_VALUE, &hKey) != ERROR_SUCCESS) {
        return false;
    }
    DWORD type = 0;
    DWORD bytes = 0;
    bool ok = false;
    if (RegQueryValueExW(hKey, valueName, nullptr, &type, nullptr, &bytes) == ERROR_SUCCESS &&
        (type == REG_SZ || type == REG_EXPAND_SZ) && bytes >= sizeof(wchar_t)) {
        std::wstring buf(bytes / sizeof(wchar_t), L'\0');
        if (RegQueryValueExW(hKey, valueName, nullptr, &type, reinterpret_cast<LPBYTE>(buf.data()), &bytes) == ERROR_SUCCESS) {
            while (!buf.empty() && buf.back() == L'\0') {
                buf.pop_back();
            }
            outVal = buf;
            ok = true;
        }
    }
    RegCloseKey(hKey);
    return ok;
}

static std::wstring ExtractBinaryPathFromCommand(const std::wstring& raw)
{
    std::wstring s = raw;
    if (s.empty()) {
        return s;
    }
    if (s[0] == L'"') {
        size_t endQ = s.find(L'"', 1);
        if (endQ != std::wstring::npos) {
            return s.substr(1, endQ - 1);
        }
    }
    size_t exePos = s.find(L".exe");
    if (exePos != std::wstring::npos) {
        return s.substr(0, exePos + 4);
    }
    size_t dllPos = s.find(L".dll");
    if (dllPos != std::wstring::npos) {
        return s.substr(0, dllPos + 4);
    }
    size_t comma = s.find(L',');
    if (comma != std::wstring::npos) {
        return s.substr(0, comma);
    }
    return s;
}

static bool PointsToMissingOldMpcBe(const std::wstring& rawValue)
{
    std::wstring pathStr = ExtractBinaryPathFromCommand(rawValue);
    if (pathStr.empty()) {
        return false;
    }
    if (pathStr.find(L"MPC-BE.1.9.1.x64") == std::wstring::npos &&
        pathStr.find(L"mpcbevideorender") == std::wstring::npos) {
        return false;
    }
    std::error_code ec;
    return !fs::exists(fs::path(pathStr), ec);
}

static std::wstring NormalizeDirNoSlash(std::wstring p)
{
    while (p.size() > 3 && (p.back() == L'\\' || p.back() == L'/')) {
        p.pop_back();
    }
    return p;
}

static bool EqualsIgnoreCase(const std::wstring& a, const std::wstring& b)
{
    return CompareStringOrdinal(a.c_str(), -1, b.c_str(), -1, TRUE) == CSTR_EQUAL;
}

static void UpdateUserPathEnv(const fs::path& dir, bool add)
{
    std::wstring cleanDir = NormalizeDirNoSlash(dir.wstring());
    std::wstring curPath;
    ReadRegSz(HKEY_CURRENT_USER, L"Environment", L"Path", curPath);

    std::vector<std::wstring> parts;
    size_t start = 0;
    bool found = false;
    while (start <= curPath.size()) {
        size_t semi = curPath.find(L';', start);
        std::wstring seg = (semi == std::wstring::npos)
            ? curPath.substr(start)
            : curPath.substr(start, semi - start);
        if (!seg.empty()) {
            std::wstring normSeg = NormalizeDirNoSlash(seg);
            if (EqualsIgnoreCase(normSeg, cleanDir)) {
                found = true;
                if (add) {
                    parts.push_back(cleanDir);
                }
            } else {
                parts.push_back(seg);
            }
        }
        if (semi == std::wstring::npos) {
            break;
        }
        start = semi + 1;
    }

    if (add && !found) {
        parts.push_back(cleanDir);
    }

    std::wstring rebuilt;
    for (size_t i = 0; i < parts.size(); ++i) {
        if (i > 0) {
            rebuilt += L";";
        }
        rebuilt += parts[i];
    }

    SetRegValue(HKEY_CURRENT_USER, L"Environment", L"Path", REG_EXPAND_SZ, rebuilt);
    DWORD_PTR res = 0;
    SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, reinterpret_cast<LPARAM>(L"Environment"), SMTO_ABORTIFHUNG, 3000, &res);
}

static void DeleteStaleNamedValues(HKEY root, const std::wstring& subkey, const std::wstring& needle)
{
    HKEY hKey = nullptr;
    if (RegOpenKeyExW(root, subkey.c_str(), 0, KEY_QUERY_VALUE | KEY_SET_VALUE, &hKey) != ERROR_SUCCESS) {
        return;
    }
    std::vector<std::wstring> toDelete;
    DWORD idx = 0;
    wchar_t nameBuf[2048];
    while (true) {
        DWORD nameLen = static_cast<DWORD>(std::size(nameBuf));
        LSTATUS st = RegEnumValueW(hKey, idx, nameBuf, &nameLen, nullptr, nullptr, nullptr, nullptr);
        if (st == ERROR_NO_MORE_ITEMS) {
            break;
        }
        if (st == ERROR_SUCCESS) {
            std::wstring valName(nameBuf, nameLen);
            if (valName.find(needle) != std::wstring::npos) {
                std::wstring bin = ExtractBinaryPathFromCommand(valName);
                std::error_code ec;
                if (bin.empty() || !fs::exists(fs::path(bin), ec)) {
                    toDelete.push_back(valName);
                }
            }
        }
        ++idx;
    }
    for (const auto& name : toDelete) {
        RegDeleteValueW(hKey, name.c_str());
    }
    RegCloseKey(hKey);
}

static void CleanOpenWithListSetupEntries()
{
    for (const wchar_t* ext : kMediaExtensions) {
        std::wstring listKey = std::wstring(L"Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FileExts\\") + ext + L"\\OpenWithList";
        HKEY hKey = nullptr;
        if (RegOpenKeyExW(HKEY_CURRENT_USER, listKey.c_str(), 0, KEY_QUERY_VALUE | KEY_SET_VALUE, &hKey) == ERROR_SUCCESS) {
            std::vector<std::wstring> toRemove;
            wchar_t valName[128];
            wchar_t dataBuf[512];
            DWORD idx = 0;
            while (true) {
                DWORD nLen = static_cast<DWORD>(std::size(valName));
                DWORD dBytes = sizeof(dataBuf);
                DWORD type = 0;
                LSTATUS st = RegEnumValueW(hKey, idx, valName, &nLen, nullptr, &type, reinterpret_cast<LPBYTE>(dataBuf), &dBytes);
                if (st == ERROR_NO_MORE_ITEMS) {
                    break;
                }
                if (st == ERROR_SUCCESS && type == REG_SZ) {
                    std::wstring valStr(dataBuf);
                    if (valStr == L"MPC-BE-Stream-Portable-Setup.exe" || valStr == L"MPC-BE-Stream-Setup.exe") {
                        toRemove.push_back(std::wstring(valName, nLen));
                    }
                }
                ++idx;
            }
            for (const auto& n : toRemove) {
                RegDeleteValueW(hKey, n.c_str());
            }
            RegCloseKey(hKey);
        }
    }
}

static std::vector<std::wstring> EnumMpcBe64ProgIdsFromHklm()
{
    std::vector<std::wstring> progIds;
    HKEY hClasses = nullptr;
    if (RegOpenKeyExW(HKEY_LOCAL_MACHINE, L"SOFTWARE\\Classes", 0, KEY_ENUMERATE_SUB_KEYS, &hClasses) != ERROR_SUCCESS) {
        return progIds;
    }
    DWORD idx = 0;
    wchar_t nameBuf[256];
    while (true) {
        DWORD nameLen = static_cast<DWORD>(std::size(nameBuf));
        LSTATUS st = RegEnumKeyExW(hClasses, idx, nameBuf, &nameLen, nullptr, nullptr, nullptr, nullptr);
        if (st == ERROR_NO_MORE_ITEMS) {
            break;
        }
        if (st == ERROR_SUCCESS) {
            std::wstring keyName(nameBuf, nameLen);
            if (keyName.rfind(L"mpc-be64.", 0) == 0) {
                progIds.push_back(keyName);
            }
        }
        ++idx;
    }
    RegCloseKey(hClasses);
    return progIds;
}

static void RegisterPerUserMediaAssociations(const fs::path& targetDir)
{
    const fs::path exePath = targetDir / L"mpc-be64.exe";
    const fs::path iconLib = targetDir / L"mpciconlib.dll";
    const fs::path shellExt = targetDir / L"MPCBEShellExt64.dll";
    const fs::path mpcVrAx = targetDir / L"MpcVideoRenderer64.ax";
    const std::wstring exeQuotedOpen = L"\"" + exePath.wstring() + L"\" \"%1\"";
    const std::wstring exeDefaultIcon = L"\"" + exePath.wstring() + L"\",0";

    SetRegSz(HKEY_CURRENT_USER, L"Software\\MPC-BE.ShellExt", L"MpcPath", exePath.wstring());
    std::error_code ec;
    if (fs::exists(shellExt, ec)) {
        SetRegSz(
            HKEY_CURRENT_USER,
            L"Software\\Classes\\CLSID\\{A2CF4243-6525-4764-B3F5-2FCDE2F47989}\\InprocServer32",
            nullptr,
            shellExt.wstring()
        );
        SetRegSz(
            HKEY_CURRENT_USER,
            L"Software\\Classes\\CLSID\\{A2CF4243-6525-4764-B3F5-2FCDE2F47989}\\InprocServer32",
            L"ThreadingModel",
            L"Apartment"
        );
    }
    if (fs::exists(mpcVrAx, ec)) {
        SetRegSz(
            HKEY_CURRENT_USER,
            L"Software\\Classes\\CLSID\\{71F080AA-8661-4093-B15E-4F6903E77D0A}",
            nullptr,
            L"MPC Video Renderer"
        );
        SetRegSz(
            HKEY_CURRENT_USER,
            L"Software\\Classes\\CLSID\\{71F080AA-8661-4093-B15E-4F6903E77D0A}\\InprocServer32",
            nullptr,
            mpcVrAx.wstring()
        );
        SetRegSz(
            HKEY_CURRENT_USER,
            L"Software\\Classes\\CLSID\\{71F080AA-8661-4093-B15E-4F6903E77D0A}\\InprocServer32",
            L"ThreadingModel",
            L"Both"
        );
        SetRegSz(
            HKEY_CURRENT_USER,
            L"Software\\Classes\\CLSID\\{083863F1-70DE-11D0-BD40-00A0C911CE86}\\Instance\\{71F080AA-8661-4093-B15E-4F6903E77D0A}",
            L"FriendlyName",
            L"MPC Video Renderer"
        );
        SetRegSz(
            HKEY_CURRENT_USER,
            L"Software\\Classes\\CLSID\\{083863F1-70DE-11D0-BD40-00A0C911CE86}\\Instance\\{71F080AA-8661-4093-B15E-4F6903E77D0A}",
            L"CLSID",
            L"{71F080AA-8661-4093-B15E-4F6903E77D0A}"
        );
    }

    SetRegSz(HKEY_CURRENT_USER, L"Software\\Classes\\Applications\\mpc-be64.exe", L"FriendlyAppName", L"MPC-BE Stream (@code_ec)");
    SetRegSz(HKEY_CURRENT_USER, L"Software\\Classes\\Applications\\mpc-be64.exe\\DefaultIcon", nullptr, exeDefaultIcon);
    SetRegSz(HKEY_CURRENT_USER, L"Software\\Classes\\Applications\\mpc-be64.exe\\shell\\open\\command", nullptr, exeQuotedOpen);
    for (const wchar_t* ext : kMediaExtensions) {
        SetRegSz(HKEY_CURRENT_USER, L"Software\\Classes\\Applications\\mpc-be64.exe\\SupportedTypes", ext, L"");
    }

    SetRegSz(HKEY_CURRENT_USER, L"Software\\Classes\\MPCBEStream.Media", nullptr, L"MPC-BE Stream Media (@code_ec)");
    SetRegSz(HKEY_CURRENT_USER, L"Software\\Classes\\MPCBEStream.Media", L"FriendlyTypeName", L"MPC-BE Stream Media (@code_ec)");
    SetRegSz(HKEY_CURRENT_USER, L"Software\\Classes\\MPCBEStream.Media\\DefaultIcon", nullptr, exeDefaultIcon);
    SetRegSz(HKEY_CURRENT_USER, L"Software\\Classes\\MPCBEStream.Media\\shell\\open\\command", nullptr, exeQuotedOpen);

    SetRegSz(HKEY_CURRENT_USER, L"Software\\Clients\\Media\\MPC-BE Stream\\Capabilities", L"ApplicationName", L"MPC-BE Stream (@code_ec)");
    SetRegSz(HKEY_CURRENT_USER, L"Software\\Clients\\Media\\MPC-BE Stream\\Capabilities", L"ApplicationDescription", L"Direct network media & HDR player by @code_ec (https://t.me/code_ec)");
    SetRegSz(HKEY_CURRENT_USER, L"Software\\Clients\\Media\\MPC-BE Stream\\Capabilities", L"ApplicationIcon", exeDefaultIcon);
    for (const wchar_t* ext : kMediaExtensions) {
        SetRegSz(HKEY_CURRENT_USER, L"Software\\Clients\\Media\\MPC-BE Stream\\Capabilities\\FileAssociations", ext, L"MPCBEStream.Media");
        SetRegNone(HKEY_CURRENT_USER, std::wstring(L"Software\\Classes\\") + ext + L"\\OpenWithProgids", L"MPCBEStream.Media");
        SetRegNone(HKEY_CURRENT_USER, std::wstring(L"Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FileExts\\") + ext + L"\\OpenWithProgids", L"MPCBEStream.Media");
    }
    SetRegSz(HKEY_CURRENT_USER, L"Software\\RegisteredApplications", L"MPC-BE Stream", L"Software\\Clients\\Media\\MPC-BE Stream\\Capabilities");

    const bool hasIconLib = fs::exists(iconLib, ec);
    for (const auto& progId : EnumMpcBe64ProgIdsFromHklm()) {
        std::wstring hkcuBase = L"Software\\Classes\\" + progId;
        SetRegSz(HKEY_CURRENT_USER, hkcuBase + L"\\shell\\open\\command", nullptr, exeQuotedOpen);
        std::wstring oldIcon;
        std::wstring newIcon = exeDefaultIcon;
        if (hasIconLib && ReadRegSz(HKEY_LOCAL_MACHINE, L"SOFTWARE\\Classes\\" + progId + L"\\DefaultIcon", nullptr, oldIcon)) {
            size_t comma = oldIcon.rfind(L',');
            if (comma != std::wstring::npos) {
                newIcon = L"\"" + iconLib.wstring() + L"\"" + oldIcon.substr(comma);
            }
        }
        SetRegSz(HKEY_CURRENT_USER, hkcuBase + L"\\DefaultIcon", nullptr, newIcon);
    }

    SetRegSz(HKEY_CURRENT_USER, L"Software\\Classes\\Applications\\MPC-BE-Stream-Portable-Setup.exe", L"NoOpenWith", L"");
    SetRegSz(HKEY_CURRENT_USER, L"Software\\Classes\\Applications\\MPC-BE-Stream-Setup.exe", L"NoOpenWith", L"");
    CleanOpenWithListSetupEntries();
    DeleteStaleNamedValues(HKEY_CURRENT_USER, L"Software\\Classes\\Local Settings\\Software\\Microsoft\\Windows\\Shell\\MuiCache", L"MPC-BE.1.9.1.x64");
    DeleteStaleNamedValues(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows NT\\CurrentVersion\\AppCompatFlags\\Compatibility Assistant\\Store", L"MPC-BE.1.9.1.x64");
    DeleteStaleNamedValues(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FeatureUsage\\AppBadgeUpdated", L"MPC-BE.1.9.1.x64");
    DeleteStaleNamedValues(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FeatureUsage\\AppLaunch", L"MPC-BE.1.9.1.x64");
    DeleteStaleNamedValues(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FeatureUsage\\AppSwitched", L"MPC-BE.1.9.1.x64");
    DeleteStaleNamedValues(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FeatureUsage\\ShowJumpView", L"MPC-BE.1.9.1.x64");
    DeleteStaleNamedValues(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\CurrentVersion\\Search\\JumplistData", L"MPC-BE.1.9.1.x64");

    SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, nullptr, nullptr);
}

static bool HasStaleHklmMpcBe()
{
    std::wstring val;
    if (ReadRegSz(HKEY_LOCAL_MACHINE, L"SOFTWARE\\Classes\\mpc-be64.mkv\\shell\\open\\command", nullptr, val) && PointsToMissingOldMpcBe(val)) {
        return true;
    }
    if (ReadRegSz(HKEY_LOCAL_MACHINE, L"SOFTWARE\\Clients\\Media\\MPC-BE\\Capabilities", L"ApplicationIcon", val) && PointsToMissingOldMpcBe(val)) {
        return true;
    }
    return false;
}

static bool FixLegacyHklmAssociations(const fs::path& targetDir)
{
    HKEY testKey = nullptr;
    if (RegOpenKeyExW(HKEY_LOCAL_MACHINE, L"SOFTWARE\\Clients\\Media", 0, KEY_SET_VALUE, &testKey) != ERROR_SUCCESS) {
        return false;
    }
    RegCloseKey(testKey);

    const fs::path exePath = targetDir / L"mpc-be64.exe";
    const fs::path iconLib = targetDir / L"mpciconlib.dll";
    const fs::path shellExt = targetDir / L"MPCBEShellExt64.dll";
    const fs::path mpcVrAx = targetDir / L"MpcVideoRenderer64.ax";
    const std::wstring exeQuotedOpen = L"\"" + exePath.wstring() + L"\" \"%1\"";
    const std::wstring exeDefaultIcon = L"\"" + exePath.wstring() + L"\",0";
    std::error_code ec;
    const bool hasIconLib = fs::exists(iconLib, ec);

    std::wstring curVal;
    if (ReadRegSz(HKEY_LOCAL_MACHINE, L"SOFTWARE\\Clients\\Media\\MPC-BE\\Capabilities", L"ApplicationIcon", curVal) && PointsToMissingOldMpcBe(curVal)) {
        SetRegSz(HKEY_LOCAL_MACHINE, L"SOFTWARE\\Clients\\Media\\MPC-BE\\Capabilities", L"ApplicationIcon", exeDefaultIcon);
        SetRegSz(HKEY_LOCAL_MACHINE, L"SOFTWARE\\Clients\\Media\\MPC-BE\\Capabilities", L"ApplicationName", L"MPC-BE Stream (@code_ec)");
    }

    if (fs::exists(shellExt, ec) &&
        ReadRegSz(HKEY_LOCAL_MACHINE, L"SOFTWARE\\Classes\\CLSID\\{A2CF4243-6525-4764-B3F5-2FCDE2F47989}\\InprocServer32", nullptr, curVal) &&
        PointsToMissingOldMpcBe(curVal)) {
        SetRegSz(HKEY_LOCAL_MACHINE, L"SOFTWARE\\Classes\\CLSID\\{A2CF4243-6525-4764-B3F5-2FCDE2F47989}\\InprocServer32", nullptr, shellExt.wstring());
    }

    if (fs::exists(mpcVrAx, ec) &&
        ReadRegSz(HKEY_LOCAL_MACHINE, L"SOFTWARE\\Classes\\CLSID\\{71F080AA-8661-4093-B15E-4F6903E77D0A}\\InprocServer32", nullptr, curVal) &&
        PointsToMissingOldMpcBe(curVal)) {
        SetRegSz(HKEY_LOCAL_MACHINE, L"SOFTWARE\\Classes\\CLSID\\{71F080AA-8661-4093-B15E-4F6903E77D0A}\\InprocServer32", nullptr, mpcVrAx.wstring());
    }

    for (const auto& progId : EnumMpcBe64ProgIdsFromHklm()) {
        std::wstring cmdKey = L"SOFTWARE\\Classes\\" + progId + L"\\shell\\open\\command";
        if (ReadRegSz(HKEY_LOCAL_MACHINE, cmdKey, nullptr, curVal) && PointsToMissingOldMpcBe(curVal)) {
            SetRegSz(HKEY_LOCAL_MACHINE, cmdKey, nullptr, exeQuotedOpen);
        }
        std::wstring iconKey = L"SOFTWARE\\Classes\\" + progId + L"\\DefaultIcon";
        if (ReadRegSz(HKEY_LOCAL_MACHINE, iconKey, nullptr, curVal) && PointsToMissingOldMpcBe(curVal)) {
            std::wstring newIcon = exeDefaultIcon;
            if (hasIconLib) {
                size_t comma = curVal.rfind(L',');
                if (comma != std::wstring::npos) {
                    newIcon = L"\"" + iconLib.wstring() + L"\"" + curVal.substr(comma);
                }
            }
            SetRegSz(HKEY_LOCAL_MACHINE, iconKey, nullptr, newIcon);
        }
    }

    SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, nullptr, nullptr);
    return true;
}

static bool CreateShellShortcut(
    const fs::path& linkPath,
    const fs::path& targetExe,
    const fs::path& workDir,
    const std::wstring& args,
    const std::wstring& desc)
{
    HRESULT hrCo = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    IShellLinkW* psl = nullptr;
    HRESULT hr = CoCreateInstance(CLSID_ShellLink, nullptr, CLSCTX_INPROC_SERVER, IID_IShellLinkW, reinterpret_cast<void**>(&psl));
    bool ok = false;

    if (SUCCEEDED(hr) && psl) {
        psl->SetPath(targetExe.c_str());
        psl->SetWorkingDirectory(workDir.c_str());
        if (!args.empty()) {
            psl->SetArguments(args.c_str());
        }
        psl->SetDescription(desc.c_str());
        psl->SetIconLocation(targetExe.c_str(), 0);

        IPersistFile* ppf = nullptr;
        if (SUCCEEDED(psl->QueryInterface(IID_IPersistFile, reinterpret_cast<void**>(&ppf))) && ppf) {
            std::error_code ec;
            fs::create_directories(linkPath.parent_path(), ec);
            ok = SUCCEEDED(ppf->Save(linkPath.c_str(), TRUE));
            ppf->Release();
        }
        psl->Release();
    }
    if (SUCCEEDED(hrCo)) {
        CoUninitialize();
    }
    return ok;
}

static fs::path GetKnownFolderPath(REFKNOWNFOLDERID rfid)
{
    PWSTR psz = nullptr;
    fs::path out;
    if (SUCCEEDED(SHGetKnownFolderPath(rfid, 0, nullptr, &psz)) && psz) {
        out = psz;
        CoTaskMemFree(psz);
    }
    return out;
}

static void CreateDesktopAndStartMenuShortcuts(const fs::path& targetDir)
{
    const fs::path playerExe = targetDir / L"mpc-be64.exe";
    const fs::path uninstExe = targetDir / L"uninstall.exe";
    const fs::path desktopDir = GetKnownFolderPath(FOLDERID_Desktop);
    const fs::path programsDir = GetKnownFolderPath(FOLDERID_Programs);

    if (!desktopDir.empty()) {
        CreateShellShortcut(
            desktopDir / L"MPC-PE Pink Edition.lnk",
            playerExe,
            targetDir,
            L"",
            L"MPC-PE 1.9.3.2.1 (Pink Edition) (@code_ec)"
        );
    }
    if (!programsDir.empty()) {
        fs::path menuDir = programsDir / L"MPC-PE Pink Edition";
        CreateShellShortcut(
            menuDir / L"MPC-PE Pink Edition.lnk",
            playerExe,
            targetDir,
            L"",
            L"MPC-PE 1.9.3.2.1 (Pink Edition) (@code_ec)"
        );
        std::error_code ec;
        if (fs::exists(uninstExe, ec)) {
            CreateShellShortcut(
                menuDir / L"Uninstall MPC-PE Pink Edition.lnk",
                uninstExe,
                targetDir,
                L"--uninstall --dir \"" + targetDir.wstring() + L"\"",
                L"Uninstall MPC-PE (Pink Edition)"
            );
        }
    }
}

static void RegisterUninstallEntry(const fs::path& targetDir)
{
    wchar_t selfPath[MAX_PATH] = {};
    GetModuleFileNameW(nullptr, selfPath, MAX_PATH);
    fs::path uninstExe = targetDir / L"uninstall.exe";
    std::error_code ec;
    fs::copy_file(selfPath, uninstExe, fs::copy_options::overwrite_existing, ec);

    const std::wstring uninstCmd = L"\"" + uninstExe.wstring() + L"\" --uninstall --dir \"" + targetDir.wstring() + L"\"";
    const std::wstring key = L"Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\MPC-PE Pink Edition";
    SetRegSz(HKEY_CURRENT_USER, key, L"DisplayName", L"MPC-PE 1.9.3.2.1 (Pink Edition) (@code_ec)");
    SetRegSz(HKEY_CURRENT_USER, key, L"DisplayVersion", L"1.9.3.2.1");
    SetRegSz(HKEY_CURRENT_USER, key, L"Publisher", L"@code_ec (https://t.me/code_ec)");
    SetRegSz(HKEY_CURRENT_USER, key, L"URLInfoAbout", L"https://t.me/code_ec");
    SetRegSz(HKEY_CURRENT_USER, key, L"InstallLocation", targetDir.wstring());
    SetRegSz(HKEY_CURRENT_USER, key, L"DisplayIcon", (targetDir / L"mpc-be64.exe").wstring());
    SetRegSz(HKEY_CURRENT_USER, key, L"UninstallString", uninstCmd);
    HKEY hKey = nullptr;
    if (RegOpenKeyExW(HKEY_CURRENT_USER, key.c_str(), 0, KEY_SET_VALUE, &hKey) == ERROR_SUCCESS) {
        DWORD one = 1;
        RegSetValueExW(hKey, L"NoModify", 0, REG_DWORD, reinterpret_cast<const BYTE*>(&one), sizeof(one));
        RegSetValueExW(hKey, L"NoRepair", 0, REG_DWORD, reinterpret_cast<const BYTE*>(&one), sizeof(one));
        RegCloseKey(hKey);
    }
}

static bool RunUninstall(const fs::path& targetDir, bool silent)
{
    UpdateUserPathEnv(targetDir, false);

    const fs::path desktopDir = GetKnownFolderPath(FOLDERID_Desktop);
    const fs::path programsDir = GetKnownFolderPath(FOLDERID_Programs);
    std::error_code ec;
    if (!desktopDir.empty()) {
        fs::remove(desktopDir / L"MPC-PE Pink Edition.lnk", ec);
        fs::remove(desktopDir / L"MPC-BE Stream.lnk", ec);
    }
    if (!programsDir.empty()) {
        fs::remove_all(programsDir / L"MPC-PE Pink Edition", ec);
        fs::remove_all(programsDir / L"MPC-BE Stream", ec);
    }

    RegDeleteTreeW(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\MPC-PE Pink Edition");
    RegDeleteTreeW(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\MPC-BE Stream");
    RegDeleteTreeW(HKEY_CURRENT_USER, L"Software\\Clients\\Media\\MPC-BE Stream");
    HKEY hReg = nullptr;
    if (RegOpenKeyExW(HKEY_CURRENT_USER, L"Software\\RegisteredApplications", 0, KEY_SET_VALUE, &hReg) == ERROR_SUCCESS) {
        RegDeleteValueW(hReg, L"MPC-BE Stream");
        RegCloseKey(hReg);
    }

    for (const auto& entry : { L"mpc-be64.exe", L"stream-core.exe", L"pe_ffi.dll", L"yt-dlp.exe", L"mpciconlib.dll", L"MPCBEShellExt64.dll", L"MpcVideoRenderer64.ax", L"start-player.cmd", L"Authors.txt", L"Authors mpc-hc team.txt", L"LICENSE.txt", L"THIRD_PARTY_LICENSES.txt", L"README.md" }) {
        fs::remove(targetDir / entry, ec);
    }
    fs::remove_all(targetDir / L"Shaders", ec);
    fs::remove_all(targetDir / L"Shaders11", ec);
    fs::remove_all(targetDir / L"logs", ec);

    fs::path uninstExe = targetDir / L"uninstall.exe";
    MoveFileExW(uninstExe.c_str(), nullptr, MOVEFILE_DELAY_UNTIL_REBOOT);
    MoveFileExW(targetDir.c_str(), nullptr, MOVEFILE_DELAY_UNTIL_REBOOT);

    if (!silent) {
        MessageBoxW(nullptr, L"MPC-PE (Pink Edition) has been uninstalled.", L"MPC-PE Uninstall", MB_OK | MB_ICONINFORMATION);
    }
    return true;
}

static void PostStatus(HWND hWnd, int pct, const std::wstring& msg)
{
    if (!hWnd || !IsWindow(hWnd)) {
        return;
    }
    auto* copy = new std::wstring(msg);
    PostMessageW(hWnd, WM_APP_STATUS, static_cast<WPARAM>(pct), reinterpret_cast<LPARAM>(copy));
}

static bool ExtractTarXzPayload(const fs::path& targetDir, HWND hNotifyWnd, std::wstring& outError)
{
    HRSRC hRes = FindResourceW(nullptr, MAKEINTRESOURCEW(101), RT_RCDATA);
    if (!hRes) {
        outError = L"Embedded compressed payload missing.";
        return false;
    }
    HGLOBAL hMem = LoadResource(nullptr, hRes);
    DWORD resSize = SizeofResource(nullptr, hRes);
    const auto* raw = static_cast<const uint8_t*>(LockResource(hMem));
    if (!raw || resSize < 32) {
        outError = L"Invalid compressed payload resource.";
        return false;
    }

    wchar_t tmpDir[MAX_PATH] = {};
    GetTempPathW(MAX_PATH, tmpDir);
    GUID pkgGuid = {};
    wchar_t guidStr[64] = {};
    if (SUCCEEDED(CoCreateGuid(&pkgGuid))) {
        swprintf_s(guidStr, L"%08lX%04X%04X%02X%02X%02X%02X%02X%02X%02X%02X",
            pkgGuid.Data1, pkgGuid.Data2, pkgGuid.Data3,
            pkgGuid.Data4[0], pkgGuid.Data4[1], pkgGuid.Data4[2], pkgGuid.Data4[3],
            pkgGuid.Data4[4], pkgGuid.Data4[5], pkgGuid.Data4[6], pkgGuid.Data4[7]);
    } else {
        swprintf_s(guidStr, L"%lu_%llu", GetCurrentProcessId(), GetTickCount64());
    }
    fs::path tmpXz = fs::path(tmpDir) / (std::wstring(L"mpcbepkg_") + guidStr + L".tar.xz");
    HANDLE hPak = CreateFileW(tmpXz.c_str(), GENERIC_WRITE, 0, nullptr, CREATE_NEW, FILE_ATTRIBUTE_TEMPORARY, nullptr);
    if (hPak == INVALID_HANDLE_VALUE) {
        outError = L"Cannot create unique temporary archive file.";
        return false;
    }
    DWORD totalWritten = 0;
    while (totalWritten < resSize) {
        DWORD chunk = (std::min)(resSize - totalWritten, static_cast<DWORD>(1024 * 1024));
        DWORD wrote = 0;
        if (!WriteFile(hPak, raw + totalWritten, chunk, &wrote, nullptr) || wrote == 0) {
            CloseHandle(hPak);
            std::error_code rmEc;
            fs::remove(tmpXz, rmEc);
            outError = L"Failed writing temporary archive.";
            return false;
        }
        totalWritten += wrote;
    }
    CloseHandle(hPak);

    std::error_code ec;
    fs::create_directories(targetDir, ec);
    if (ec) {
        fs::remove(tmpXz, ec);
        outError = L"Cannot create destination folder: " + targetDir.wstring();
        return false;
    }

    wchar_t sysDir[MAX_PATH] = {};
    GetSystemDirectoryW(sysDir, MAX_PATH);
    fs::path tarExe = fs::path(sysDir) / L"tar.exe";

    SECURITY_ATTRIBUTES sa = {};
    sa.nLength = sizeof(sa);
    sa.bInheritHandle = TRUE;
    HANDLE hRead = nullptr;
    HANDLE hWrite = nullptr;
    CreatePipe(&hRead, &hWrite, &sa, 0);
    SetHandleInformation(hRead, HANDLE_FLAG_INHERIT, 0);

    STARTUPINFOW si = {};
    si.cb = sizeof(si);
    si.dwFlags = STARTF_USESHOWWINDOW | STARTF_USESTDHANDLES;
    si.wShowWindow = SW_HIDE;
    si.hStdOutput = hWrite;
    si.hStdError = hWrite;

    std::wstring cmdLine = L"\"" + tarExe.wstring() + L"\" -xvJf \"" + tmpXz.wstring() + L"\" -C \"" + targetDir.wstring() + L"\"";
    std::vector<wchar_t> cmdBuf(cmdLine.begin(), cmdLine.end());
    cmdBuf.push_back(L'\0');

    PROCESS_INFORMATION pi = {};
    BOOL ok = CreateProcessW(tarExe.c_str(), cmdBuf.data(), nullptr, nullptr, TRUE, CREATE_NO_WINDOW, nullptr, targetDir.c_str(), &si, &pi);
    CloseHandle(hWrite);

    if (!ok) {
        CloseHandle(hRead);
        fs::remove(tmpXz, ec);
        outError = L"Failed to invoke system tar.exe decompressor.";
        return false;
    }

    std::string pipeAcc;
    int fileIdx = 0;
    char buf[1024];
    DWORD readBytes = 0;
    while (ReadFile(hRead, buf, sizeof(buf), &readBytes, nullptr) && readBytes > 0) {
        pipeAcc.append(buf, readBytes);
        size_t pos = 0;
        while ((pos = pipeAcc.find('\n')) != std::string::npos) {
            std::string line = pipeAcc.substr(0, pos);
            pipeAcc.erase(0, pos + 1);
            if (!line.empty() && line.back() == '\r') {
                line.pop_back();
            }
            if (!line.empty()) {
                ++fileIdx;
                int pct = 10 + (std::min)(fileIdx, 64) * 70 / 64;
                int wlen = MultiByteToWideChar(CP_UTF8, 0, line.c_str(), -1, nullptr, 0);
                std::wstring wline(wlen > 0 ? wlen - 1 : 0, L'\0');
                if (wlen > 1) {
                    MultiByteToWideChar(CP_UTF8, 0, line.c_str(), -1, wline.data(), wlen);
                }
                PostStatus(hNotifyWnd, pct, L"Extracting: " + wline);
            }
        }
    }

    CloseHandle(hRead);
    WaitForSingleObject(pi.hProcess, INFINITE);
    DWORD exitCode = 1;
    GetExitCodeProcess(pi.hProcess, &exitCode);
    CloseHandle(pi.hProcess);
    CloseHandle(pi.hThread);
    fs::remove(tmpXz, ec);

    if (exitCode != 0 || !fs::exists(targetDir / L"mpc-be64.exe", ec)) {
        outError = L"Archive extraction failed (tar exit " + std::to_wstring(exitCode) + L").";
        return false;
    }

    fs::path launcher = targetDir / L"start-player.cmd";
    std::ofstream cmdOut(launcher, std::ios::binary | std::ios::trunc);
    if (cmdOut) {
        const std::string cmdBody = "@echo off\r\nstart \"\" \"%~dp0mpc-be64.exe\" %*\r\n";
        cmdOut.write(cmdBody.data(), static_cast<std::streamsize>(cmdBody.size()));
    }
    return true;
}

static bool ExecuteInstallPipeline(const InstallOptions& opts, HWND hNotifyWnd, std::wstring& outError)
{
    PostStatus(hNotifyWnd, 5, L"Preparing compressed payload...");
    if (!ExtractTarXzPayload(opts.targetDir, hNotifyWnd, outError)) {
        return false;
    }

    if (opts.addToPath) {
        PostStatus(hNotifyWnd, 85, L"Adding installation folder to Windows PATH...");
        UpdateUserPathEnv(opts.targetDir, true);
    }

    if (opts.registerAssoc) {
        PostStatus(hNotifyWnd, 90, L"Registering Open With & file associations (@code_ec)...");
        RegisterPerUserMediaAssociations(opts.targetDir);
    }

    if (PORTABLE_MODE == 0 || opts.createShortcuts) {
        PostStatus(hNotifyWnd, 94, L"Registering Windows uninstaller entry...");
        RegisterUninstallEntry(opts.targetDir);
    }

    if (opts.createShortcuts) {
        PostStatus(hNotifyWnd, 96, L"Creating Desktop & Start Menu shortcuts...");
        CreateDesktopAndStartMenuShortcuts(opts.targetDir);
    }

    if (opts.fixLegacyHklm) {
        PostStatus(hNotifyWnd, 98, L"Updating legacy HKLM MPC-BE entries...");
        if (!FixLegacyHklmAssociations(opts.targetDir) && !opts.silent) {
            wchar_t selfPath[MAX_PATH] = {};
            GetModuleFileNameW(nullptr, selfPath, MAX_PATH);
            std::wstring params = L"--fix-legacy-admin --silent --dir \"" + opts.targetDir.wstring() + L"\"";
            SHELLEXECUTEINFOW sei = {};
            sei.cbSize = sizeof(sei);
            sei.fMask = SEE_MASK_NOCLOSEPROCESS;
            sei.lpVerb = L"runas";
            sei.lpFile = selfPath;
            sei.lpParameters = params.c_str();
            sei.nShow = SW_HIDE;
            if (ShellExecuteExW(&sei) && sei.hProcess) {
                WaitForSingleObject(sei.hProcess, 15000);
                CloseHandle(sei.hProcess);
            }
        }
    }

    PostStatus(hNotifyWnd, 100, L"Installation complete! (@code_ec - https://t.me/code_ec)");
    return true;
}

static bool PickFolderDialog(HWND hOwner, fs::path& inOutDir)
{
    HRESULT hrCo = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    IFileOpenDialog* pDlg = nullptr;
    HRESULT hr = CoCreateInstance(CLSID_FileOpenDialog, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&pDlg));
    bool picked = false;
    if (SUCCEEDED(hr) && pDlg) {
        DWORD opts = 0;
        if (SUCCEEDED(pDlg->GetOptions(&opts))) {
            pDlg->SetOptions(opts | FOS_PICKFOLDERS | FOS_PATHMUSTEXIST | FOS_FORCEFILESYSTEM);
        }
        pDlg->SetTitle(L"Select Destination Folder");
        if (SUCCEEDED(pDlg->Show(hOwner))) {
            IShellItem* pItem = nullptr;
            if (SUCCEEDED(pDlg->GetResult(&pItem)) && pItem) {
                PWSTR psz = nullptr;
                if (SUCCEEDED(pItem->GetDisplayName(SIGDN_FILESYSPATH, &psz)) && psz) {
                    fs::path chosen(psz);
                    std::wstring leaf = (PORTABLE_MODE != 0) ? L"MPC-BE-STREAM" : L"MPC-BE Stream";
                    if (chosen.filename() != leaf) {
                        chosen /= leaf;
                    }
                    inOutDir = chosen;
                    picked = true;
                    CoTaskMemFree(psz);
                }
                pItem->Release();
            }
        }
        pDlg->Release();
    }
    if (SUCCEEDED(hrCo)) {
        CoUninitialize();
    }
    return picked;
}

static fs::path ComputeDefaultDir()
{
#if PORTABLE_MODE
    wchar_t exePath[MAX_PATH] = {};
    GetModuleFileNameW(nullptr, exePath, MAX_PATH);
    return fs::path(exePath).parent_path() / L"MPC-PE";
#else
    fs::path localApp = GetKnownFolderPath(FOLDERID_LocalAppData);
    if (!localApp.empty()) {
        return localApp / L"Programs" / L"MPC-PE";
    }
    return L"C:\\MPC-PE";
#endif
}

static LRESULT CALLBACK WizardWndProc(HWND hWnd, UINT msg, WPARAM wParam, LPARAM lParam)
{
    switch (msg) {
    case WM_CREATE: {
        g_wiz.hBgBrush = CreateSolidBrush(RGB(28, 30, 34));
        g_wiz.hCardBrush = CreateSolidBrush(RGB(40, 44, 52));
        g_wiz.hIcon = static_cast<HICON>(LoadImageW(g_wiz.hInst, MAKEINTRESOURCEW(1), IMAGE_ICON, 32, 32, LR_DEFAULTCOLOR));
        g_wiz.hFontTitle = CreateFontW(-18, 0, 0, 0, FW_BOLD, FALSE, FALSE, FALSE, DEFAULT_CHARSET, 0, 0, CLEARTYPE_QUALITY, 0, L"Segoe UI");
        g_wiz.hFontUi = CreateFontW(-13, 0, 0, 0, FW_NORMAL, FALSE, FALSE, FALSE, DEFAULT_CHARSET, 0, 0, CLEARTYPE_QUALITY, 0, L"Segoe UI");

        if (g_wiz.hIcon) {
            SendMessageW(hWnd, WM_SETICON, ICON_BIG, reinterpret_cast<LPARAM>(g_wiz.hIcon));
            HWND hIco = CreateWindowExW(0, L"STATIC", nullptr, WS_CHILD | WS_VISIBLE | SS_ICON, 16, 16, 32, 32, hWnd, nullptr, g_wiz.hInst, nullptr);
            SendMessageW(hIco, STM_SETICON, reinterpret_cast<WPARAM>(g_wiz.hIcon), 0);
        }

        const wchar_t* titleText = (PORTABLE_MODE != 0)
            ? L"MPC-PE 1.9.3.2.1 — Pink Edition Portable Setup"
            : L"MPC-PE 1.9.3.2.1 — Pink Edition Installer";
        HWND hTitle = CreateWindowExW(0, L"STATIC", titleText, WS_CHILD | WS_VISIBLE, 58, 14, 430, 24, hWnd, reinterpret_cast<HMENU>(IDC_WIZ_TITLE), g_wiz.hInst, nullptr);
        SendMessageW(hTitle, WM_SETFONT, reinterpret_cast<WPARAM>(g_wiz.hFontTitle), TRUE);

        HWND hLink = CreateWindowExW(0, L"SysLink", L"MPC-PE by @code_ec (<a>https://t.me/code_ec</a>)", WS_CHILD | WS_VISIBLE | WS_TABSTOP, 58, 40, 360, 18, hWnd, reinterpret_cast<HMENU>(IDC_WIZ_LINK), g_wiz.hInst, nullptr);
        SendMessageW(hLink, WM_SETFONT, reinterpret_cast<WPARAM>(g_wiz.hFontUi), TRUE);

        HWND hSub = CreateWindowExW(0, L"STATIC", L"Destination Folder:", WS_CHILD | WS_VISIBLE, 18, 74, 220, 18, hWnd, reinterpret_cast<HMENU>(IDC_WIZ_SUB), g_wiz.hInst, nullptr);
        SendMessageW(hSub, WM_SETFONT, reinterpret_cast<WPARAM>(g_wiz.hFontUi), TRUE);

        HWND hEdit = CreateWindowExW(WS_EX_CLIENTEDGE, L"EDIT", g_wiz.opts.targetDir.c_str(), WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL, 18, 96, 386, 24, hWnd, reinterpret_cast<HMENU>(IDC_WIZ_DIR_EDIT), g_wiz.hInst, nullptr);
        SendMessageW(hEdit, WM_SETFONT, reinterpret_cast<WPARAM>(g_wiz.hFontUi), TRUE);

        HWND hBrowse = CreateWindowExW(0, L"BUTTON", L"Browse...", WS_CHILD | WS_VISIBLE | WS_TABSTOP, 412, 95, 84, 26, hWnd, reinterpret_cast<HMENU>(IDC_WIZ_BROWSE), g_wiz.hInst, nullptr);
        SendMessageW(hBrowse, WM_SETFONT, reinterpret_cast<WPARAM>(g_wiz.hFontUi), TRUE);

        HWND hChkPath = CreateWindowExW(0, L"BUTTON", L"Add install folder to Windows PATH (run anywhere)", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX, 18, 134, 460, 20, hWnd, reinterpret_cast<HMENU>(IDC_WIZ_CHK_PATH), g_wiz.hInst, nullptr);
        SendMessageW(hChkPath, WM_SETFONT, reinterpret_cast<WPARAM>(g_wiz.hFontUi), TRUE);
        SendMessageW(hChkPath, BM_SETCHECK, g_wiz.opts.addToPath ? BST_CHECKED : BST_UNCHECKED, 0);

        HWND hChkAssoc = CreateWindowExW(0, L"BUTTON", L"Register Video/Audio Open With & File Associations (@code_ec)", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX, 18, 158, 460, 20, hWnd, reinterpret_cast<HMENU>(IDC_WIZ_CHK_ASSOC), g_wiz.hInst, nullptr);
        SendMessageW(hChkAssoc, WM_SETFONT, reinterpret_cast<WPARAM>(g_wiz.hFontUi), TRUE);
        SendMessageW(hChkAssoc, BM_SETCHECK, g_wiz.opts.registerAssoc ? BST_CHECKED : BST_UNCHECKED, 0);

        HWND hChkShort = CreateWindowExW(0, L"BUTTON", L"Create Desktop & Start Menu shortcuts", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX, 18, 182, 460, 20, hWnd, reinterpret_cast<HMENU>(IDC_WIZ_CHK_SHORTCUTS), g_wiz.hInst, nullptr);
        SendMessageW(hChkShort, WM_SETFONT, reinterpret_cast<WPARAM>(g_wiz.hFontUi), TRUE);
        SendMessageW(hChkShort, BM_SETCHECK, g_wiz.opts.createShortcuts ? BST_CHECKED : BST_UNCHECKED, 0);

        const bool hasStaleHklm = HasStaleHklmMpcBe();
        g_wiz.opts.fixLegacyHklm = hasStaleHklm;
        HWND hChkHklm = CreateWindowExW(0, L"BUTTON", L"Fix old deleted MPC-BE 1.9.1 HKLM Open With entries (UAC)", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX, 18, 206, 460, 20, hWnd, reinterpret_cast<HMENU>(IDC_WIZ_CHK_FIXHKLM), g_wiz.hInst, nullptr);
        SendMessageW(hChkHklm, WM_SETFONT, reinterpret_cast<WPARAM>(g_wiz.hFontUi), TRUE);
        SendMessageW(hChkHklm, BM_SETCHECK, hasStaleHklm ? BST_CHECKED : BST_UNCHECKED, 0);
        if (!hasStaleHklm) {
            EnableWindow(hChkHklm, FALSE);
        }

        HWND hChkLaunch = CreateWindowExW(0, L"BUTTON", L"Launch MPC-PE (Pink Edition) after setup finishes", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX, 18, 230, 460, 20, hWnd, reinterpret_cast<HMENU>(IDC_WIZ_CHK_LAUNCH), g_wiz.hInst, nullptr);
        SendMessageW(hChkLaunch, WM_SETFONT, reinterpret_cast<WPARAM>(g_wiz.hFontUi), TRUE);
        SendMessageW(hChkLaunch, BM_SETCHECK, BST_CHECKED, 0);

        HWND hProg = CreateWindowExW(0, PROGRESS_CLASSW, nullptr, WS_CHILD | WS_VISIBLE | PBS_SMOOTH, 18, 266, 478, 20, hWnd, reinterpret_cast<HMENU>(IDC_WIZ_PROGRESS), g_wiz.hInst, nullptr);
        SendMessageW(hProg, PBM_SETRANGE, 0, MAKELPARAM(0, 100));
        SendMessageW(hProg, PBM_SETPOS, 0, 0);

        HWND hStat = CreateWindowExW(0, L"STATIC", L"Ready to install (compressed LZMA2 .tar.xz payload, ~13.8 MB).", WS_CHILD | WS_VISIBLE | SS_PATHELLIPSIS, 18, 294, 478, 20, hWnd, reinterpret_cast<HMENU>(IDC_WIZ_STATUS), g_wiz.hInst, nullptr);
        SendMessageW(hStat, WM_SETFONT, reinterpret_cast<WPARAM>(g_wiz.hFontUi), TRUE);

        HWND hInstBtn = CreateWindowExW(0, L"BUTTON", L"Install", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_DEFPUSHBUTTON, 314, 326, 88, 28, hWnd, reinterpret_cast<HMENU>(IDC_WIZ_INSTALL), g_wiz.hInst, nullptr);
        SendMessageW(hInstBtn, WM_SETFONT, reinterpret_cast<WPARAM>(g_wiz.hFontUi), TRUE);

        HWND hCancBtn = CreateWindowExW(0, L"BUTTON", L"Cancel", WS_CHILD | WS_VISIBLE | WS_TABSTOP, 408, 326, 88, 28, hWnd, reinterpret_cast<HMENU>(IDC_WIZ_CANCEL), g_wiz.hInst, nullptr);
        SendMessageW(hCancBtn, WM_SETFONT, reinterpret_cast<WPARAM>(g_wiz.hFontUi), TRUE);
        return 0;
    }

    case WM_CTLCOLORSTATIC: {
        HDC hdc = reinterpret_cast<HDC>(wParam);
        HWND hCtrl = reinterpret_cast<HWND>(lParam);
        const int ctrlId = hCtrl ? GetDlgCtrlID(hCtrl) : 0;
        SetTextColor(hdc, ctrlId == IDC_WIZ_TITLE ? RGB(255, 92, 168) : RGB(230, 234, 240));
        SetBkColor(hdc, RGB(28, 30, 34));
        return reinterpret_cast<LRESULT>(g_wiz.hBgBrush);
    }

    case WM_CTLCOLORDLG:
        return reinterpret_cast<LRESULT>(g_wiz.hBgBrush);

    case WM_NOTIFY: {
        auto* pnm = reinterpret_cast<NMHDR*>(lParam);
        if (pnm && pnm->idFrom == IDC_WIZ_LINK && (pnm->code == NM_CLICK || pnm->code == NM_RETURN)) {
            ShellExecuteW(hWnd, L"open", L"https://t.me/code_ec", nullptr, nullptr, SW_SHOWDEFAULT);
            return 0;
        }
        break;
    }

    case WM_COMMAND: {
        int cid = LOWORD(wParam);
        if (cid == IDC_WIZ_BROWSE && !g_wiz.installing) {
            wchar_t buf[MAX_PATH] = {};
            GetDlgItemTextW(hWnd, IDC_WIZ_DIR_EDIT, buf, MAX_PATH);
            fs::path p(buf);
            if (PickFolderDialog(hWnd, p)) {
                SetDlgItemTextW(hWnd, IDC_WIZ_DIR_EDIT, p.c_str());
            }
        } else if (cid == IDC_WIZ_CANCEL) {
            if (!g_wiz.installing) {
                DestroyWindow(hWnd);
            }
        } else if (cid == IDC_WIZ_INSTALL) {
            if (g_wiz.finished) {
                if (IsDlgButtonChecked(hWnd, IDC_WIZ_CHK_LAUNCH) == BST_CHECKED) {
                    fs::path playerExe = g_wiz.opts.targetDir / L"mpc-be64.exe";
                    ShellExecuteW(nullptr, L"open", playerExe.c_str(), nullptr, g_wiz.opts.targetDir.c_str(), SW_SHOWDEFAULT);
                }
                DestroyWindow(hWnd);
                return 0;
            }
            if (g_wiz.installing) {
                return 0;
            }
            wchar_t buf[MAX_PATH] = {};
            GetDlgItemTextW(hWnd, IDC_WIZ_DIR_EDIT, buf, MAX_PATH);
            g_wiz.opts.targetDir = buf;
            if (g_wiz.opts.targetDir.empty()) {
                MessageBoxW(hWnd, L"Please enter a valid destination folder.", L"Invalid Path", MB_OK | MB_ICONWARNING);
                return 0;
            }
            g_wiz.opts.addToPath = (IsDlgButtonChecked(hWnd, IDC_WIZ_CHK_PATH) == BST_CHECKED);
            g_wiz.opts.registerAssoc = (IsDlgButtonChecked(hWnd, IDC_WIZ_CHK_ASSOC) == BST_CHECKED);
            g_wiz.opts.createShortcuts = (IsDlgButtonChecked(hWnd, IDC_WIZ_CHK_SHORTCUTS) == BST_CHECKED);
            g_wiz.opts.fixLegacyHklm = (IsDlgButtonChecked(hWnd, IDC_WIZ_CHK_FIXHKLM) == BST_CHECKED);
            g_wiz.installing = true;

            EnableWindow(GetDlgItem(hWnd, IDC_WIZ_INSTALL), FALSE);
            EnableWindow(GetDlgItem(hWnd, IDC_WIZ_CANCEL), FALSE);
            EnableWindow(GetDlgItem(hWnd, IDC_WIZ_BROWSE), FALSE);
            EnableWindow(GetDlgItem(hWnd, IDC_WIZ_DIR_EDIT), FALSE);

            InstallOptions jobOpts = g_wiz.opts;
            HWND targetHwnd = hWnd;
            std::thread([jobOpts, targetHwnd]() {
                std::wstring err;
                bool ok = ExecuteInstallPipeline(jobOpts, targetHwnd, err);
                auto* errCopy = new std::wstring(err);
                PostMessageW(targetHwnd, WM_APP_DONE, ok ? 1 : 0, reinterpret_cast<LPARAM>(errCopy));
            }).detach();
        }
        return 0;
    }

    case WM_APP_STATUS: {
        auto* txt = reinterpret_cast<std::wstring*>(lParam);
        SendMessageW(GetDlgItem(hWnd, IDC_WIZ_PROGRESS), PBM_SETPOS, wParam, 0);
        if (txt) {
            SetDlgItemTextW(hWnd, IDC_WIZ_STATUS, txt->c_str());
            delete txt;
        }
        return 0;
    }

    case WM_APP_DONE: {
        auto* err = reinterpret_cast<std::wstring*>(lParam);
        g_wiz.installing = false;
        if (wParam == 1) {
            g_wiz.finished = true;
            SetDlgItemTextW(hWnd, IDC_WIZ_INSTALL, L"Finish");
            EnableWindow(GetDlgItem(hWnd, IDC_WIZ_INSTALL), TRUE);
            EnableWindow(GetDlgItem(hWnd, IDC_WIZ_CANCEL), TRUE);
        } else {
            EnableWindow(GetDlgItem(hWnd, IDC_WIZ_INSTALL), TRUE);
            EnableWindow(GetDlgItem(hWnd, IDC_WIZ_CANCEL), TRUE);
            EnableWindow(GetDlgItem(hWnd, IDC_WIZ_BROWSE), TRUE);
            EnableWindow(GetDlgItem(hWnd, IDC_WIZ_DIR_EDIT), TRUE);
            MessageBoxW(hWnd, err ? err->c_str() : L"Installation failed.", L"Setup Error", MB_OK | MB_ICONERROR);
        }
        delete err;
        return 0;
    }

    case WM_CLOSE:
        if (g_wiz.installing) {
            return 0;
        }
        DestroyWindow(hWnd);
        return 0;

    case WM_DESTROY:
        if (g_wiz.hFontTitle) DeleteObject(g_wiz.hFontTitle);
        if (g_wiz.hFontUi) DeleteObject(g_wiz.hFontUi);
        if (g_wiz.hBgBrush) DeleteObject(g_wiz.hBgBrush);
        if (g_wiz.hCardBrush) DeleteObject(g_wiz.hCardBrush);
        if (g_wiz.hIcon) DestroyIcon(g_wiz.hIcon);
        PostQuitMessage(0);
        return 0;
    }
    return DefWindowProcW(hWnd, msg, wParam, lParam);
}

static int RunWizardUi()
{
    INITCOMMONCONTROLSEX icc = { sizeof(icc), ICC_PROGRESS_CLASS | ICC_LINK_CLASS | ICC_STANDARD_CLASSES };
    InitCommonControlsEx(&icc);

    WNDCLASSEXW wc = {};
    wc.cbSize = sizeof(wc);
    wc.lpfnWndProc = WizardWndProc;
    wc.hInstance = g_wiz.hInst;
    wc.hCursor = LoadCursorW(nullptr, IDC_ARROW);
    wc.lpszClassName = L"MpcBeStreamSetupWizardClass";
    RegisterClassExW(&wc);

    RECT rc = { 0, 0, 514, 370 };
    DWORD style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
    AdjustWindowRect(&rc, style, FALSE);
    int w = rc.right - rc.left;
    int h = rc.bottom - rc.top;
    int sx = (GetSystemMetrics(SM_CXSCREEN) - w) / 2;
    int sy = (GetSystemMetrics(SM_CYSCREEN) - h) / 2;

    const wchar_t* winTitle = (PORTABLE_MODE != 0)
        ? L"MPC-PE 1.9.3.2.1 (Pink Edition) Portable Setup (@code_ec)"
        : L"MPC-PE 1.9.3.2.1 (Pink Edition) Setup (@code_ec)";

    g_wiz.hWnd = CreateWindowExW(0, wc.lpszClassName, winTitle, style, sx, sy, w, h, nullptr, nullptr, g_wiz.hInst, nullptr);
    ShowWindow(g_wiz.hWnd, SW_SHOW);
    UpdateWindow(g_wiz.hWnd);

    MSG msg = {};
    while (GetMessageW(&msg, nullptr, 0, 0) > 0) {
        if (!IsDialogMessageW(g_wiz.hWnd, &msg)) {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    return 0;
}

int WINAPI wWinMain(HINSTANCE hInst, HINSTANCE, PWSTR, int)
{
    g_wiz.hInst = hInst;
    g_wiz.opts.targetDir = ComputeDefaultDir();

    int argc = 0;
    LPWSTR* argv = CommandLineToArgvW(GetCommandLineW(), &argc);
    bool help = false;
    bool registerOnly = false;
    bool fixLegacyAdmin = false;
    bool uninstall = false;
    bool relaunch = false;
    DWORD waitPid = 0;

    for (int i = 1; i < argc; ++i) {
        std::wstring arg = argv[i];
        if (arg == L"--silent" || arg == L"/S") {
            g_wiz.opts.silent = true;
        } else if (arg == L"--help" || arg == L"-h" || arg == L"/?") {
            help = true;
        } else if (arg == L"--register") {
            registerOnly = true;
        } else if (arg == L"--fix-legacy-admin") {
            fixLegacyAdmin = true;
        } else if (arg == L"--uninstall") {
            uninstall = true;
        } else if (arg == L"--relaunch") {
            relaunch = true;
        } else if (arg == L"--wait-pid" && i + 1 < argc) {
            waitPid = wcstoul(argv[++i], nullptr, 10);
        } else if (arg == L"--no-path") {
            g_wiz.opts.addToPath = false;
        } else if (arg == L"--shortcuts") {
            g_wiz.opts.createShortcuts = true;
        } else if (arg == L"--dir" && i + 1 < argc) {
            g_wiz.opts.targetDir = argv[++i];
        }
    }
    if (argv) {
        LocalFree(argv);
    }

    if (help) {
        MessageBoxW(
            nullptr,
            L"MPC-PE 1.9.3.2.1 (Pink Edition) Setup (@code_ec - https://t.me/code_ec)\n\n"
            L"GUI Wizard:\n"
            L"  Run without arguments for interactive wizard.\n\n"
            L"Silent CLI:\n"
            L"  --silent --dir \"C:\\Path\\MPC-PE\" [--no-path] [--shortcuts] [--wait-pid PID] [--relaunch]\n"
            L"  --register --dir \"C:\\Path\\MPC-PE\"\n"
            L"  --fix-legacy-admin --dir \"C:\\Path\\MPC-PE\"\n"
            L"  --uninstall --dir \"C:\\Path\\MPC-PE\"",
            L"MPC-PE (Pink Edition) Setup",
            MB_OK | MB_ICONINFORMATION
        );
        return 0;
    }

    if (uninstall) {
        RunUninstall(g_wiz.opts.targetDir, g_wiz.opts.silent);
        return 0;
    }

    if (fixLegacyAdmin) {
        RegisterPerUserMediaAssociations(g_wiz.opts.targetDir);
        bool ok = FixLegacyHklmAssociations(g_wiz.opts.targetDir);
        return ok ? 0 : 2;
    }

    if (registerOnly) {
        RegisterPerUserMediaAssociations(g_wiz.opts.targetDir);
        if (g_wiz.opts.addToPath) {
            UpdateUserPathEnv(g_wiz.opts.targetDir, true);
        }
        return 0;
    }

    if (g_wiz.opts.silent) {
        if (waitPid > 0) {
            HANDLE hParent = OpenProcess(SYNCHRONIZE, FALSE, waitPid);
            if (hParent) {
                DWORD wr = WaitForSingleObject(hParent, 30000);
                CloseHandle(hParent);
                if (wr == WAIT_TIMEOUT) {
                    return 2;
                }
                Sleep(400);
            }
        }
        std::wstring err;
        if (!ExecuteInstallPipeline(g_wiz.opts, nullptr, err)) {
            return 1;
        }
        if (relaunch) {
            fs::path playerExe = g_wiz.opts.targetDir / L"mpc-be64.exe";
            std::wstring cmdLine = L"\"" + playerExe.wstring() + L"\"";
            std::vector<wchar_t> cmdBuf(cmdLine.begin(), cmdLine.end());
            cmdBuf.push_back(L'\0');
            STARTUPINFOW si = {};
            si.cb = sizeof(si);
            PROCESS_INFORMATION pi = {};
            if (CreateProcessW(
                    playerExe.c_str(),
                    cmdBuf.data(),
                    nullptr,
                    nullptr,
                    FALSE,
                    0,
                    nullptr,
                    g_wiz.opts.targetDir.c_str(),
                    &si,
                    &pi)) {
                CloseHandle(pi.hThread);
                CloseHandle(pi.hProcess);
            }
            wchar_t selfPath[MAX_PATH] = {};
            if (GetModuleFileNameW(nullptr, selfPath, MAX_PATH) > 0) {
                fs::path selfFs(selfPath);
                std::wstring leaf = selfFs.filename().wstring();
                if (_wcsicmp(leaf.c_str(), L"MPC-PE-Update.exe") == 0) {
                    MoveFileExW(selfFs.c_str(), nullptr, MOVEFILE_DELAY_UNTIL_REBOOT);
                }
            }
        }
        return 0;
    }

    return RunWizardUi();
}
