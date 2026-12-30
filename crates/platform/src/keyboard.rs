//! Keyboard and text service profiles. An app's own V/E switch remains its notification icon.
use crate::util::{hwnd, reg_bytes, reg_text, reg_u32, text};
use windows::core::{factory, Interface, Result, GUID, HSTRING, PWSTR};
use windows::Win32::Foundation::{ERROR_NO_MORE_ITEMS, HWND, LPARAM, WPARAM};
use windows::Win32::Globalization::*;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::Registry::{RegCloseKey, RegEnumValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_DWORD};
use windows::Win32::System::WinRT::IInputPaneInterop;
use windows::Win32::UI::Input::Ime::ImmGetDefaultIMEWnd;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, GetKeyboardLayoutList, LoadKeyboardLayoutW, ACTIVATE_KEYBOARD_LAYOUT_FLAGS, HKL, KLF_NOTELLSHELL, KLF_SUBSTITUTE_OK};
use windows::Win32::UI::TextServices::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::ViewManagement::InputPane;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    handle: isize,
    klid: u32,
    language: u16,
    class: GUID,
    id: GUID,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    pub profile: Profile,
    pub code: String,
    pub region: String,
    pub language: String,
    pub name: String,
}

fn locale(language: u16, field: u32) -> String {
    let mut buf = [0; 128];
    unsafe { GetLocaleInfoW(language as u32, field, Some(&mut buf)) };
    text(&buf)
}

fn describe(profile: Profile, name: String) -> Layout {
    let lang = profile.language;
    let code = locale(lang, LOCALE_SISO639LANGNAME2).to_uppercase();
    let region = locale(lang, LOCALE_SISO3166CTRYNAME);
    let language = locale(lang, LOCALE_SLOCALIZEDDISPLAYNAME);
    let code = if code.is_empty() { format!("{lang:04X}") } else { code };
    Layout { profile, code, region, language, name }
}

fn tip_badge(name: &str, region: &str) -> String {
    let lower = name.to_lowercase();
    if lower.contains("telex") {
        "Telex".into()
    } else if lower.contains("number-key") || lower.contains("vni") {
        "VNI".into()
    } else if lower.contains("pinyin") {
        "Pinyin".into()
    } else if lower.contains("wubi") {
        "Wubi".into()
    } else if lower.contains("bopomofo") || lower.contains("zhuyin") {
        "Zhuyin".into()
    } else if lower.contains("cangjie") || lower.contains("changjie") {
        "Cangjie".into()
    } else if lower.contains("quick") {
        "Quick".into()
    } else if lower.contains("romaji") {
        "Romaji".into()
    } else if lower.contains("dvorak") {
        "DV".into()
    } else if lower.contains("colemak") {
        "CMK".into()
    } else {
        let trimmed = name.trim();
        if !trimmed.is_empty() && trimmed.len() <= 6 && trimmed.is_ascii() {
            trimmed.into()
        } else {
            region.into()
        }
    }
}

fn parse_guid(s: &str) -> Option<GUID> {
    let s = s.trim().strip_prefix('{')?.strip_suffix('}')?;
    let mut parts = s.split('-');
    let (d1, d2, d3, d4, d5) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || d1.len() != 8 || d2.len() != 4 || d3.len() != 4 || d4.len() != 4 || d5.len() != 12 {
        return None;
    }
    let data1 = u32::from_str_radix(d1, 16).ok()?;
    let data2 = u16::from_str_radix(d2, 16).ok()?;
    let data3 = u16::from_str_radix(d3, 16).ok()?;
    let tail = format!("{d4}{d5}");
    let mut bytes = [0u8; 8];
    for (i, slot) in bytes.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&tail[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(GUID::from_values(data1, data2, data3, bytes))
}

fn parse_tip_entry(s: &str) -> Option<(u16, Option<u32>, GUID, GUID)> {
    let (lang_hex, rest) = s.trim().split_once(':')?;
    let lang = u16::from_str_radix(lang_hex.trim(), 16).ok()?;
    let rest = rest.trim();
    if let Some(mid) = rest.find("}{") {
        let class = parse_guid(&rest[..=mid])?;
        let id = parse_guid(&rest[mid + 1..])?;
        if class == GUID::zeroed() || id == GUID::zeroed() {
            return None;
        }
        Some((lang, None, class, id))
    } else {
        let klid = u32::from_str_radix(rest, 16).ok()?;
        Some((lang, Some(klid), GUID::zeroed(), GUID::zeroed()))
    }
}

fn focus_window(window: isize) -> HWND {
    let root = hwnd(window);
    if window == 0 {
        return root;
    }
    unsafe {
        let tid = GetWindowThreadProcessId(root, None);
        let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        if tid != 0 && GetGUIThreadInfo(tid, &mut info).is_ok() && !info.hwndFocus.is_invalid() {
            return info.hwndFocus;
        }
    }
    root
}

/// The input language belongs to the thread with keyboard focus, which may be a child window.
fn thread(window: isize) -> u32 {
    if window == 0 {
        return 0;
    }
    unsafe { GetWindowThreadProcessId(focus_window(window), None) }
}

pub fn current(window: isize) -> isize {
    unsafe { GetKeyboardLayout(thread(window)).0 as isize }
}

fn manager() -> Result<ITfInputProcessorProfileMgr> {
    unsafe { CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER) }
}

fn loaded_hkls() -> Vec<isize> {
    let count = unsafe { GetKeyboardLayoutList(None) }.max(0) as usize;
    if count == 0 {
        return vec![];
    }
    let mut handles = vec![HKL::default(); count];
    let n = unsafe { GetKeyboardLayoutList(Some(&mut handles)) }.max(0) as usize;
    handles.into_iter().take(n).map(|h| h.0 as isize).filter(|&h| h != 0).collect()
}

fn make_hkl(device: u16, lang: u16) -> isize {
    (((u32::from(device)) << 16) | u32::from(lang)) as i32 as isize
}

fn substitute_device(lang: u16) -> Option<u16> {
    let text = reg_text(HKEY_CURRENT_USER, r"Keyboard Layout\Substitutes", &format!("{lang:08x}"))?;
    u32::from_str_radix(text.trim(), 16).ok().map(|v| v as u16)
}

fn resolve_klid_hkl(lang: u16, klid: u32, hkls: &[isize]) -> isize {
    let dev = klid as u16;
    if let Some(&h) = hkls.iter().find(|&&h| (h as u16) == lang && ((h as u32 >> 16) as u16) == dev) {
        return h;
    }
    if (klid >> 16) != 0 {
        if let Ok(h) = unsafe { LoadKeyboardLayoutW(&HSTRING::from(format!("{klid:08X}")), ACTIVATE_KEYBOARD_LAYOUT_FLAGS(KLF_NOTELLSHELL.0 | KLF_SUBSTITUTE_OK.0)) } {
            let raw = h.0 as isize;
            if raw != 0 {
                return raw;
            }
        }
        if let Some(&h) = hkls.iter().find(|&&h| (h as u16) == lang && ((h as u32 >> 16) as u16) >= 0xf000) {
            return h;
        }
    }
    make_hkl(dev, lang)
}

fn resolve_tip_hkl(lang: u16, sub_hkl: isize, hkls: &[isize]) -> isize {
    if sub_hkl != 0 {
        return sub_hkl;
    }
    if let Some(dev) = substitute_device(lang) {
        let wanted = make_hkl(dev, lang);
        return hkls.iter().copied().find(|&h| h == wanted).unwrap_or(wanted);
    }
    hkls.iter().copied().find(|&h| (h as u16) == lang).unwrap_or_else(|| make_hkl(lang, lang))
}

fn layout(handle: isize) -> Layout {
    let language = handle as u16;
    let device = (handle as u32 >> 16) as u16;
    let key = format!(r"SYSTEM\CurrentControlSet\Control\Keyboard Layouts\{device:08X}");
    let name = reg_text(HKEY_LOCAL_MACHINE, &key, "Layout Text").unwrap_or_else(|| format!("{device:04X}"));
    let mut item = describe(Profile { handle, klid: u32::from(device), language, ..Default::default() }, name);
    // English (United Kingdom) can use a US keyboard. The second line identifies the keyboard.
    if device != language && device != 0 && device < 0xe000 {
        let country = locale(device, LOCALE_SISO3166CTRYNAME);
        if !country.is_empty() {
            item.region = country;
        }
    }
    item
}

fn layout_from_klid(handle: isize, language: u16, klid: u32) -> Layout {
    let key = format!(r"SYSTEM\CurrentControlSet\Control\Keyboard Layouts\{klid:08X}");
    let name = reg_text(HKEY_LOCAL_MACHINE, &key, "Layout Text").unwrap_or_else(|| format!("{klid:08X}"));
    let mut item = describe(Profile { handle, klid, language, ..Default::default() }, name);
    let device = klid as u16;
    if (klid >> 16) != 0 {
        item.region = tip_badge(&item.name, &item.region);
    } else if device != language && device != 0 && device < 0xe000 {
        let country = locale(device, LOCALE_SISO3166CTRYNAME);
        if !country.is_empty() {
            item.region = country;
        }
    }
    item
}

fn reg_multi_sz(root: HKEY, path: &str, name: &str) -> Vec<String> {
    let Some(bytes) = reg_bytes(root, path, name) else { return vec![] };
    let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    units.split(|&u| u == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
}

fn reg_tip_values(root: HKEY, path: &str) -> Vec<(String, u32)> {
    let mut out = vec![];
    unsafe {
        let mut k = HKEY::default();
        if RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ, &mut k).is_ok() {
            let mut idx = 0u32;
            loop {
                let mut name_buf = [0u16; 256];
                let mut name_len = name_buf.len() as u32;
                let mut kind = 0u32;
                let status = RegEnumValueW(k, idx, Some(PWSTR(name_buf.as_mut_ptr())), &mut name_len, None, Some(&mut kind), None, None);
                if status == ERROR_NO_MORE_ITEMS {
                    break;
                }
                idx += 1;
                if status.is_ok() && kind == REG_DWORD.0 {
                    let name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
                    if name.contains(':') {
                        let order = reg_u32(root, path, &name).unwrap_or(u32::MAX);
                        out.push((name, order));
                    }
                }
            }
            let _ = RegCloseKey(k);
        }
    }
    out.sort_by_key(|(_, order)| *order);
    out
}

fn tip_description(names: Option<&ITfInputProcessorProfiles>, lang: u16, class: &GUID, id: &GUID) -> String {
    let desc = names.and_then(|n| unsafe { n.GetLanguageProfileDescription(class, lang, id) }.ok()).map(|s| s.to_string()).unwrap_or_default();
    if desc.trim().is_empty() {
        locale(lang, LOCALE_SLOCALIZEDDISPLAYNAME)
    } else {
        desc
    }
}

/// Authoritative Windows 10/11 user language & input method list in Win+Space order.
fn user_profile_layouts(hkls: &[isize]) -> Vec<Layout> {
    let tags = reg_multi_sz(HKEY_CURRENT_USER, r"Control Panel\International\User Profile", "Languages");
    if tags.is_empty() {
        return vec![];
    }
    let names = manager().ok().and_then(|m| m.cast::<ITfInputProcessorProfiles>().ok());
    let mut out: Vec<Layout> = vec![];
    for tag in tags {
        let subkey = format!(r"Control Panel\International\User Profile\{tag}");
        for (entry, _) in reg_tip_values(HKEY_CURRENT_USER, &subkey) {
            let Some((lang, klid, class, id)) = parse_tip_entry(&entry) else { continue };
            let item = if let Some(klid) = klid {
                let handle = resolve_klid_hkl(lang, klid, hkls);
                layout_from_klid(handle, lang, klid)
            } else {
                let handle = resolve_tip_hkl(lang, 0, hkls);
                let desc = tip_description(names.as_ref(), lang, &class, &id);
                let mut item = describe(Profile { handle, klid: 0, language: lang, class, id }, desc);
                item.region = tip_badge(&item.name, &item.region);
                item
            };
            if !out.iter().any(|l| l.profile.language == item.profile.language && l.profile.class == item.profile.class && l.profile.id == item.profile.id && l.profile.klid == item.profile.klid) {
                out.push(item);
            }
        }
    }
    out
}

/// Fallback when the User Profile registry list is absent.
fn fallback_layouts(hkls: &[isize]) -> Vec<Layout> {
    let mut layouts = profiles(hkls).unwrap_or_default();
    for &raw in hkls {
        let lang = raw as u16;
        let covered_by_tip = layouts.iter().any(|l| l.profile.language == lang && l.profile.class != GUID::zeroed());
        if raw != 0 && !covered_by_tip && !layouts.iter().any(|l| l.profile.handle == raw) {
            layouts.push(layout(raw));
        }
    }
    layouts
}

/// Text Services also exposes input methods with the same language as another layout.
fn profiles(hkls: &[isize]) -> Result<Vec<Layout>> {
    unsafe {
        let mgr = manager()?;
        let names: ITfInputProcessorProfiles = mgr.cast()?;
        let list = mgr.EnumProfiles(0)?;
        let mut result = vec![];
        let mut record = [TF_INPUTPROCESSORPROFILE::default()];
        let mut count = 0;
        while list.Next(&mut record, &mut count).is_ok() && count == 1 {
            let p = record[0];
            if p.dwFlags & TF_IPP_FLAG_ENABLED == 0 || p.catid != GUID_TFCAT_TIP_KEYBOARD || p.dwProfileType != TF_PROFILETYPE_INPUTPROCESSOR {
                continue;
            }
            let handle = resolve_tip_hkl(p.langid, p.hklSubstitute.0 as isize, hkls);
            let profile = Profile { handle, klid: 0, language: p.langid, class: p.clsid, id: p.guidProfile };
            let name = tip_description(Some(&names), p.langid, &p.clsid, &p.guidProfile);
            let mut item = describe(profile, name);
            item.region = tip_badge(&item.name, &item.region);
            if p.dwFlags & TF_IPP_FLAG_ACTIVE != 0 {
                result.insert(0, item);
            } else {
                result.push(item);
            }
        }
        Ok(result)
    }
}

fn active_tsf_profile() -> Option<(u16, GUID, GUID)> {
    unsafe {
        let mgr = manager().ok()?;
        let mut p = TF_INPUTPROCESSORPROFILE::default();
        mgr.GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &mut p).ok()?;
        let (clsid, id) = if p.dwProfileType == TF_PROFILETYPE_INPUTPROCESSOR { (p.clsid, p.guidProfile) } else { (GUID::zeroed(), GUID::zeroed()) };
        (p.langid != 0).then_some((p.langid, clsid, id))
    }
}

fn default_tip(lang: u16) -> Option<(GUID, GUID)> {
    unsafe {
        let mgr = manager().ok()?;
        let mut active = TF_INPUTPROCESSORPROFILE::default();
        if mgr.GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &mut active).is_ok()
            && active.dwProfileType == TF_PROFILETYPE_INPUTPROCESSOR
            && active.langid == lang
            && active.clsid != GUID::zeroed()
            && active.guidProfile != GUID::zeroed()
        {
            return Some((active.clsid, active.guidProfile));
        }
        let profiles: ITfInputProcessorProfiles = mgr.cast().ok()?;
        let (mut clsid, mut guid) = (GUID::default(), GUID::default());
        profiles.GetDefaultLanguageProfile(lang, &GUID_TFCAT_TIP_KEYBOARD, &mut clsid, &mut guid).ok()?;
        (clsid != GUID::zeroed() && guid != GUID::zeroed()).then_some((clsid, guid))
    }
}

const WM_IME_CTRL: u32 = 0x0283;
const IMC_GETCONVERSIONMODE: usize = 0x0001;
const IMC_SETCONVERSIONMODE: usize = 0x0002;
const IMC_GETOPENSTATUS: usize = 0x0005;
const IMC_SETOPENSTATUS: usize = 0x0006;
const IME_CMODE_NATIVE: usize = 0x0001;

fn ime_control(ime_wnd: HWND, cmd: usize, data: isize) -> Option<usize> {
    if ime_wnd.is_invalid() {
        return None;
    }
    let mut result = 0usize;
    let ok = unsafe { SendMessageTimeoutW(ime_wnd, WM_IME_CTRL, WPARAM(cmd), LPARAM(data), SEND_MESSAGE_TIMEOUT_FLAGS(SMTO_ABORTIFHUNG.0 | SMTO_BLOCK.0), 60, Some(&mut result)) };
    (ok.0 != 0).then_some(result)
}

fn cjk_mode_label(lang: u16, is_tip: bool, native: bool) -> Option<&'static str> {
    if !is_tip {
        return None;
    }
    match lang & 0x03ff {
        0x04 => Some(if native { "中" } else { "英" }),
        0x11 => Some(if native { "あ" } else { "A" }),
        0x12 => Some(if native { "가" } else { "A" }),
        _ => None,
    }
}

fn query_ime_mode(window: isize, lang: u16, is_tip: bool) -> Option<&'static str> {
    let primary = lang & 0x03ff;
    if !is_tip || window == 0 || !matches!(primary, 0x04 | 0x11 | 0x12) {
        return None;
    }
    let ime_wnd = unsafe { ImmGetDefaultIMEWnd(focus_window(window)) };
    let open = ime_control(ime_wnd, IMC_GETOPENSTATUS, 0)? != 0;
    let native = if primary == 0x11 { open } else { open && (ime_control(ime_wnd, IMC_GETCONVERSIONMODE, 0).unwrap_or(IME_CMODE_NATIVE) & IME_CMODE_NATIVE != 0) };
    cjk_mode_label(lang, true, native)
}

/// Toggle the active CJK IME between native and English/alphanumeric input.
pub fn toggle_ime_mode(window: isize) -> bool {
    if window == 0 {
        return false;
    }
    let primary = (current(window) as u16) & 0x03ff;
    if !matches!(primary, 0x04 | 0x11 | 0x12) {
        return false;
    }
    let ime_wnd = unsafe { ImmGetDefaultIMEWnd(focus_window(window)) };
    let Some(open) = ime_control(ime_wnd, IMC_GETOPENSTATUS, 0) else { return false };
    let conv = ime_control(ime_wnd, IMC_GETCONVERSIONMODE, 0).unwrap_or(IME_CMODE_NATIVE);
    if primary == 0x11 {
        let next_open = usize::from(open == 0);
        if next_open != 0 && (conv & IME_CMODE_NATIVE) == 0 {
            let _ = ime_control(ime_wnd, IMC_SETCONVERSIONMODE, (conv | IME_CMODE_NATIVE) as isize);
        }
        ime_control(ime_wnd, IMC_SETOPENSTATUS, next_open as isize).is_some()
    } else {
        let native = open != 0 && (conv & IME_CMODE_NATIVE != 0);
        if native {
            ime_control(ime_wnd, IMC_SETCONVERSIONMODE, (conv & !IME_CMODE_NATIVE) as isize).is_some()
        } else {
            if open == 0 {
                let _ = ime_control(ime_wnd, IMC_SETOPENSTATUS, 1);
            }
            ime_control(ime_wnd, IMC_SETCONVERSIONMODE, (conv | IME_CMODE_NATIVE) as isize).is_some()
        }
    }
}

#[derive(Default)]
pub struct Keyboards {
    pub layouts: Vec<Layout>,
    pub active: usize,
    pub ime_mode: Option<&'static str>,
    state_key: (isize, GUID, Option<&'static str>),
}
impl Keyboards {
    pub fn selected(&self) -> Option<&Layout> {
        self.layouts.get(self.active)
    }

    /// Refresh labels only on a layout, TIP profile or IME mode change, or when the picker opens.
    pub fn refresh(&mut self, window: isize, force: bool) -> bool {
        let handle = current(window);
        let active_tsf = if handle == 0 { active_tsf_profile() } else { None };
        let lang = if handle != 0 { handle as u16 } else { active_tsf.map_or(0, |(l, _, _)| l) };
        let tip = active_tsf.filter(|(_, c, _)| *c != GUID::zeroed()).map(|(_, c, id)| (c, id)).or_else(|| (lang != 0).then(|| default_tip(lang)).flatten());
        let mode = query_ime_mode(window, lang, tip.is_some());
        let key = (handle, tip.map_or(GUID::zeroed(), |(_, id)| id), mode);
        if !force && self.state_key == key && !self.layouts.is_empty() {
            return false;
        }
        self.state_key = key;
        let hkls = loaded_hkls();
        let mut layouts = user_profile_layouts(&hkls);
        if layouts.is_empty() {
            layouts = fallback_layouts(&hkls);
        }
        let active = tip
            .and_then(|(clsid, id)| layouts.iter().position(|l| l.profile.language == lang && l.profile.class == clsid && l.profile.id == id))
            .or_else(|| (handle != 0).then(|| layouts.iter().position(|l| l.profile.class == GUID::zeroed() && l.profile.handle == handle)).flatten())
            .or_else(|| (handle != 0).then(|| layouts.iter().position(|l| l.profile.handle == handle)).flatten())
            .or_else(|| (lang != 0).then(|| layouts.iter().position(|l| l.profile.language == lang)).flatten())
            .unwrap_or_else(|| {
                if handle != 0 {
                    layouts.push(layout(handle));
                    layouts.len() - 1
                } else {
                    0
                }
            });
        let selected_tip = layouts.get(active).is_some_and(|l| l.profile.class != GUID::zeroed());
        let mode = if selected_tip { mode } else { None };
        self.state_key.2 = mode;
        let changed = self.active != active || self.ime_mode != mode || self.layouts != layouts;
        self.layouts = layouts;
        self.active = active;
        self.ime_mode = mode;
        changed
    }
}

pub fn select(window: isize, p: Profile) -> Result<()> {
    let mut hkl = p.handle;
    let is_tip = p.class != GUID::zeroed();
    if !is_tip && p.klid != 0 && (hkl == 0 || !loaded_hkls().contains(&hkl)) {
        if let Ok(loaded) = unsafe { LoadKeyboardLayoutW(&HSTRING::from(format!("{:08X}", p.klid)), ACTIVATE_KEYBOARD_LAYOUT_FLAGS(KLF_NOTELLSHELL.0 | KLF_SUBSTITUTE_OK.0)) } {
            let raw = loaded.0 as isize;
            if raw != 0 {
                hkl = raw;
            }
        }
    }
    let tsf_res = unsafe {
        let mgr = manager()?;
        if is_tip {
            if let Ok(profiles) = mgr.cast::<ITfInputProcessorProfiles>() {
                let _ = profiles.SetDefaultLanguageProfile(p.language, &p.class, &p.id);
                let _ = profiles.ChangeCurrentLanguage(p.language);
            }
            mgr.ActivateProfile(TF_PROFILETYPE_INPUTPROCESSOR, p.language, &p.class, &p.id, HKL::default(), TF_IPPMF_FORSESSION | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE)
        } else {
            mgr.ActivateProfile(TF_PROFILETYPE_KEYBOARDLAYOUT, p.language, &GUID::zeroed(), &GUID::zeroed(), HKL(hkl as _), TF_IPPMF_FORSESSION | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE)
        }
    };
    let mut posted = false;
    if hkl != 0 && window != 0 {
        let root = hwnd(window);
        let focus = focus_window(window);
        unsafe {
            posted = PostMessageW(Some(focus), WM_INPUTLANGCHANGEREQUEST, WPARAM(0), LPARAM(hkl)).is_ok();
            if focus != root {
                posted |= PostMessageW(Some(root), WM_INPUTLANGCHANGEREQUEST, WPARAM(0), LPARAM(hkl)).is_ok();
            }
        }
    }
    if posted {
        Ok(())
    } else {
        tsf_res
    }
}

pub fn show_touch(window: isize) -> Result<bool> {
    let interop = factory::<InputPane, IInputPaneInterop>()?;
    let pane: InputPane = unsafe { interop.GetForWindow(hwnd(window))? };
    pane.TryShow()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_input_language_is_independent_of_the_shell_translation() {
        assert_eq!(layout(0x04090409).code, "ENG");
        assert_eq!(layout(0x04090409).region, "US");
        assert_eq!(layout(0x04090809).region, "US");
        assert_ne!(layout(0x04090809).language, layout(0x04090409).language);
        assert_eq!(layout(0x042a042a).code, "VIE");
        let mut k = Keyboards::default();
        assert!(k.refresh(crate::wins::foreground(), true));
        assert!(k.selected().is_some());
        for layout in &k.layouts {
            assert!(!layout.code.is_empty());
            assert!(!layout.name.is_empty());
            assert_ne!(layout.profile.language, 0);
        }
    }

    #[test]
    fn parses_user_profile_tip_entries() {
        let (lang, klid, class, id) = parse_tip_entry("0409:00000409").unwrap();
        assert_eq!((lang, klid, class, id), (0x0409, Some(0x00000409), GUID::zeroed(), GUID::zeroed()));

        let (lang, klid, class, id) = parse_tip_entry("042A:{C2CB2CF0-AF47-413E-9780-8BC3A3C16068}{5FB02EC5-0A77-4684-B4FA-DEF8A2195628}").unwrap();
        assert_eq!((lang, klid), (0x042A, None));
        assert_eq!(class, GUID::from_values(0xC2CB2CF0, 0xAF47, 0x413E, [0x97, 0x80, 0x8B, 0xC3, 0xA3, 0xC1, 0x60, 0x68]));
        assert_eq!(id, GUID::from_values(0x5FB02EC5, 0x0A77, 0x4684, [0xB4, 0xFA, 0xDE, 0xF8, 0xA2, 0x19, 0x56, 0x28]));

        assert!(parse_tip_entry("not-a-tip").is_none());
        assert!(parse_tip_entry("042A:{00000000-0000-0000-0000-000000000000}{5FB02EC5-0A77-4684-B4FA-DEF8A2195628}").is_none());
    }

    #[test]
    fn tip_badges_distinguish_input_methods() {
        assert_eq!(tip_badge("Vietnamese Telex", "VN"), "Telex");
        assert_eq!(tip_badge("Vietnamese Number-key-based", "VN"), "VNI");
        assert_eq!(tip_badge("Microsoft Pinyin", "CN"), "Pinyin");
        assert_eq!(tip_badge("Microsoft Wubi", "CN"), "Wubi");
        assert_eq!(tip_badge("Microsoft IME", "JP"), "JP");
        assert_eq!(tip_badge("US", "US"), "US");
    }

    #[test]
    fn cjk_mode_labels_only_apply_to_cjk_input_methods() {
        assert_eq!(cjk_mode_label(0x0804, true, true), Some("中"));
        assert_eq!(cjk_mode_label(0x0804, true, false), Some("英"));
        assert_eq!(cjk_mode_label(0x0411, true, true), Some("あ"));
        assert_eq!(cjk_mode_label(0x0411, true, false), Some("A"));
        assert_eq!(cjk_mode_label(0x0412, true, true), Some("가"));
        assert_eq!(cjk_mode_label(0x0412, true, false), Some("A"));
        assert_eq!(cjk_mode_label(0x042A, true, true), None);
        assert_eq!(cjk_mode_label(0x0804, false, true), None);
    }
}
