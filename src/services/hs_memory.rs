//! Reads a few values straight out of Hearthstone's memory, the way
//! HDT and Firestone do on Windows. Under Proton/Wine the game is an
//! ordinary Linux process, so its memory can be read through
//! `/proc/<pid>/mem` (read-only; nothing is ever written).
//!
//! Hearthstone is a Unity game running on Mono. The walk follows
//! Firestone's open-source reader (Zero-to-Heroes/unity-spy-.net4.5, MIT,
//! itself based on hackf5/unityspy): find `mono-2.0-bdwgc.dll`, take the
//! root domain from its exported `mono_get_root_domain`, find the
//! `Assembly-CSharp` image, look classes up in its class cache, and read
//! static and instance fields. Struct offsets are Firestone's x64 set for
//! Unity 2022.3 / 6000.3 (they're the same).
//!
//! The native Linux client (hearthstone-linux-gui) runs the same Mono as an ELF
//! library, `libmonobdwgc-2.0.so`; see [`Runtime`] for how its structs differ.
//!
//! What we read: `GameState.s_instance.m_availableRacesInBattlegroundsExcludingAmalgam`,
//! the lobby's tribes.

use std::collections::HashMap;
use std::fs::File;
use std::io;
use std::os::unix::fs::FileExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tracing::{debug, info, warn};

/// Mono struct offsets (x64, Unity 2022.3 / 6000.3).
mod off {
    pub const DOMAIN_ASSEMBLIES: u64 = 160;
    pub const ASSEMBLY_NAME: u64 = 16;
    pub const ASSEMBLY_IMAGE: u64 = 96;
    pub const IMAGE_CLASS_CACHE: u64 = 1232;
    pub const HASH_SIZE: u64 = 24;
    pub const HASH_TABLE: u64 = 32;
    pub const CLASS_KIND: u64 = 27;
    pub const CLASS_PARENT: u64 = 48;
    pub const CLASS_NESTED_IN: u64 = 56;
    pub const CLASS_NAME: u64 = 72;
    pub const CLASS_NAMESPACE: u64 = 80;
    pub const CLASS_VTABLE_SIZE: u64 = 92;
    pub const CLASS_FIELDS: u64 = 152;
    pub const CLASS_RUNTIME_INFO: u64 = 208;
    pub const CLASS_SIZES: u64 = 144;
    pub const CLASS_GENERIC_CLASS: u64 = 240;
    pub const CLASS_FIELD_COUNT: u64 = 256;
    pub const CLASS_NEXT_CACHE: u64 = 264;
    pub const FIELD_SIZE: u64 = 32;
    pub const RUNTIME_INFO_VTABLES: u64 = 8;
    pub const VTABLE_STATIC_DATA: u64 = 72;
    pub const ARRAY_LENGTH: u64 = 24;
    pub const ARRAY_DATA: u64 = 32;
}

/// Which build of Mono the game runs on.
///
/// On Linux, gcc/clang pack the bitfields near the start of `MonoClass` tighter
/// than MSVC does, so every pointer field after them sits 8 bytes lower than in
/// [`off`]; the same goes for `MonoDomain`'s assembly list. The other structs
/// are identical. (Checked against the accessors exported by the Linux library
/// of Unity 6000.3, e.g. `mono_class_get_name` = `mov 0x40(%rdi),%rax`.)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Runtime {
    /// Windows client under Wine/Proton.
    Windows,
    /// Native Linux client.
    Linux,
}

impl Runtime {
    /// Position of a `MonoClass`/`MonoDomain` pointer field listed in [`off`].
    const fn at(self, windows_offset: u64) -> u64 {
        match self {
            Self::Windows => windows_offset,
            Self::Linux => windows_offset - 8,
        }
    }
}

const KIND_GINST: u8 = 3;
const TYPE_ATTR_STATIC: u32 = 0x10;

#[derive(Debug, thiserror::Error)]
pub enum MemError {
    #[error("Hearthstone isn't running")]
    NotRunning,
    #[error(
        "not allowed to read Hearthstone's memory ({0}). Linux only lets a program read the memory \
         of programs it started itself: start the game with `penguinstone --launch <command>`. \
         Or allow it for every program: `sudo sysctl kernel.yama.ptrace_scope=0` (until reboot)"
    )]
    NoAccess(io::Error),
    #[error("{0}")]
    NotFound(String),
    #[error("read failed at {0:#x}: {1}")]
    Read(u64, io::Error),
}

/// Where bytes come from (the game, or a fake in tests).
pub trait Memory {
    fn read(&self, addr: u64, buf: &mut [u8]) -> io::Result<()>;
}

/// Another process's memory through `/proc/<pid>/mem`.
pub struct ProcMemory {
    file: File,
}

impl ProcMemory {
    pub fn open(pid: i32) -> Result<Self, MemError> {
        let file = File::open(format!("/proc/{pid}/mem")).map_err(|e| match e.kind() {
            io::ErrorKind::PermissionDenied => MemError::NoAccess(e),
            io::ErrorKind::NotFound => MemError::NotRunning,
            _ => MemError::NoAccess(e),
        })?;
        Ok(Self { file })
    }
}

impl Memory for ProcMemory {
    fn read(&self, addr: u64, buf: &mut [u8]) -> io::Result<()> {
        self.file.read_exact_at(buf, addr)
    }
}

/// Typed reads on top of [`Memory`].
struct Reader<M: Memory> {
    mem: M,
}

impl<M: Memory> Reader<M> {
    fn bytes<const N: usize>(&self, addr: u64) -> Result<[u8; N], MemError> {
        let mut b = [0u8; N];
        self.mem.read(addr, &mut b).map_err(|e| {
            if e.raw_os_error() == Some(libc_eperm()) {
                MemError::NoAccess(e)
            } else {
                MemError::Read(addr, e)
            }
        })?;
        Ok(b)
    }
    fn u8(&self, addr: u64) -> Result<u8, MemError> {
        Ok(self.bytes::<1>(addr)?[0])
    }
    fn i32(&self, addr: u64) -> Result<i32, MemError> {
        Ok(i32::from_le_bytes(self.bytes::<4>(addr)?))
    }
    fn u32(&self, addr: u64) -> Result<u32, MemError> {
        Ok(u32::from_le_bytes(self.bytes::<4>(addr)?))
    }
    fn u16(&self, addr: u64) -> Result<u16, MemError> {
        Ok(u16::from_le_bytes(self.bytes::<2>(addr)?))
    }
    fn ptr(&self, addr: u64) -> Result<u64, MemError> {
        Ok(u64::from_le_bytes(self.bytes::<8>(addr)?))
    }
    /// A NUL-terminated ASCII/UTF-8 string (at most `max` bytes).
    fn cstr(&self, addr: u64, max: usize) -> Result<String, MemError> {
        if addr == 0 {
            return Ok(String::new());
        }
        let mut out = Vec::new();
        let mut chunk = [0u8; 64];
        let mut a = addr;
        while out.len() < max {
            // Don't read across a page boundary in one go (the next page may
            // not be mapped).
            let room = (4096 - (a % 4096)) as usize;
            let n = room.min(chunk.len());
            self.mem.read(a, &mut chunk[..n]).map_err(|e| MemError::Read(a, e))?;
            if let Some(z) = chunk[..n].iter().position(|&c| c == 0) {
                out.extend_from_slice(&chunk[..z]);
                return Ok(String::from_utf8_lossy(&out).into_owned());
            }
            out.extend_from_slice(&chunk[..n]);
            a += n as u64;
        }
        Ok(String::from_utf8_lossy(&out).into_owned())
    }
}

fn libc_eperm() -> i32 {
    1
}

#[derive(Debug, Clone)]
struct Field {
    name: String,
    offset: i32,
    is_static: bool,
}

/// An attached Mono runtime.
pub struct Mono<M: Memory> {
    r: Reader<M>,
    runtime: Runtime,
    image: u64,
    classes: HashMap<String, u64>,
    field_cache: std::cell::RefCell<HashMap<(u64, String), Field>>,
}

impl<M: Memory> Mono<M> {
    /// Attaches given the address of `mono_get_root_domain`.
    pub fn attach(mem: M, runtime: Runtime, root_domain_fn: u64) -> Result<Self, MemError> {
        let r = Reader { mem };
        // Builds with control-flow protection start with endbr64.
        let root_domain_fn = if r.bytes::<4>(root_domain_fn)? == [0xf3, 0x0f, 0x1e, 0xfa] {
            root_domain_fn + 4
        } else {
            root_domain_fn
        };
        // mov rax, [rip + disp32] ; ret   (48 8B 05 <disp32> C3)
        let op = r.bytes::<3>(root_domain_fn)?;
        if op != [0x48, 0x8b, 0x05] {
            return Err(MemError::NotFound(format!(
                "mono_get_root_domain doesn't start with mov rax,[rip+x] (found {op:02x?})"
            )));
        }
        let disp = r.i32(root_domain_fn + 3)? as i64;
        let domain_slot = (root_domain_fn as i64 + 7 + disp) as u64;
        let domain = r.ptr(domain_slot)?;
        if domain == 0 {
            return Err(MemError::NotFound("Mono root domain is null (game still starting?)".into()));
        }
        debug!("Mono root domain at {domain:#x}");

        let mut node = r.ptr(domain + runtime.at(off::DOMAIN_ASSEMBLIES))?;
        let mut seen = 0;
        while node != 0 && seen < 1000 {
            let assembly = r.ptr(node)?;
            if assembly != 0 {
                let name = r.cstr(r.ptr(assembly + off::ASSEMBLY_NAME)?, 128)?;
                if name == "Assembly-CSharp" {
                    let image = r.ptr(assembly + off::ASSEMBLY_IMAGE)?;
                    debug!("Assembly-CSharp image at {image:#x}");
                    return Ok(Self {
                        r,
                        runtime,
                        image,
                        classes: HashMap::new(),
                        field_cache: std::cell::RefCell::new(HashMap::new()),
                    });
                }
            }
            node = r.ptr(node + 8)?;
            seen += 1;
        }
        Err(MemError::NotFound(format!("Assembly-CSharp not loaded ({seen} assemblies seen)")))
    }

    /// Finds a class by (non-nested) name in Assembly-CSharp.
    fn class(&mut self, name: &str) -> Result<u64, MemError> {
        if let Some(&c) = self.classes.get(name) {
            return Ok(c);
        }
        let cache = self.image + off::IMAGE_CLASS_CACHE;
        let size = self.r.u32(cache + off::HASH_SIZE)? as u64;
        let table = self.r.ptr(cache + off::HASH_TABLE)?;
        if size == 0 || size > 1_000_000 || table == 0 {
            return Err(MemError::NotFound(format!("class cache looks wrong (size {size})")));
        }
        // Prefer a top-level class in the global namespace (Hearthstone's
        // own GameState etc.), else take any class with the name.
        let mut fallback = None;
        for i in 0..size {
            let mut class = self.r.ptr(table + i * 8)?;
            let mut chain = 0;
            while class != 0 && chain < 10_000 {
                let n = self.r.cstr(self.r.ptr(class + self.runtime.at(off::CLASS_NAME))?, 256)?;
                if n == name {
                    let ns = self.r.cstr(self.r.ptr(class + self.runtime.at(off::CLASS_NAMESPACE))?, 256)?;
                    let nested = self.r.ptr(class + self.runtime.at(off::CLASS_NESTED_IN))?;
                    if ns.is_empty() && nested == 0 {
                        self.classes.insert(name.to_string(), class);
                        return Ok(class);
                    }
                    fallback.get_or_insert(class);
                }
                class = self.r.ptr(class + self.runtime.at(off::CLASS_NEXT_CACHE))?;
                chain += 1;
            }
        }
        match fallback {
            Some(c) => {
                self.classes.insert(name.to_string(), c);
                Ok(c)
            }
            None => Err(MemError::NotFound(format!("class {name} not found"))),
        }
    }

    /// Fields of a class and its parents.
    fn fields(&self, class: u64) -> Result<Vec<Field>, MemError> {
        let mut out = Vec::new();
        let mut c = class;
        let mut depth = 0;
        while c != 0 && depth < 32 {
            let mut def = c;
            if self.r.u8(c + off::CLASS_KIND)? & 7 == KIND_GINST {
                // A generic instance (List<T>): fields live on the definition.
                let generic = self.r.ptr(c + self.runtime.at(off::CLASS_GENERIC_CLASS))?;
                def = self.r.ptr(generic)?;
            }
            let first = self.r.ptr(def + self.runtime.at(off::CLASS_FIELDS))?;
            let count = self.r.i32(def + self.runtime.at(off::CLASS_FIELD_COUNT))?.clamp(0, 4096) as u64;
            if first != 0 {
                for i in 0..count {
                    let f = first + i * off::FIELD_SIZE;
                    let ty = self.r.ptr(f)?;
                    if ty == 0 {
                        break;
                    }
                    let attrs = self.r.u32(ty + 8)?;
                    out.push(Field {
                        name: self.r.cstr(self.r.ptr(f + 8)?, 256)?,
                        offset: self.r.i32(f + 24)?,
                        is_static: attrs & TYPE_ATTR_STATIC != 0,
                    });
                }
            }
            c = self.r.ptr(c + self.runtime.at(off::CLASS_PARENT))?;
            depth += 1;
        }
        Ok(out)
    }

    fn field(&self, class: u64, name: &str) -> Result<Field, MemError> {
        let key = (class, name.to_string());
        if let Some(f) = self.field_cache.borrow().get(&key) {
            return Ok(f.clone());
        }
        let f = self
            .fields(class)?
            .into_iter()
            .find(|f| f.name == name)
            .ok_or_else(|| MemError::NotFound(format!("field {name} not found")))?;
        self.field_cache.borrow_mut().insert(key, f.clone());
        Ok(f)
    }

    /// Address of a class's static field storage.
    fn static_data(&self, class: u64) -> Result<u64, MemError> {
        let info = self.r.ptr(class + self.runtime.at(off::CLASS_RUNTIME_INFO))?;
        if info == 0 {
            return Err(MemError::NotFound("class not initialised yet".into()));
        }
        let vtable = self.r.ptr(info + off::RUNTIME_INFO_VTABLES)?;
        let vtable_size = self.r.i32(class + self.runtime.at(off::CLASS_VTABLE_SIZE))?.max(0) as u64;
        self.r.ptr(vtable + off::VTABLE_STATIC_DATA + vtable_size * 8)
    }

    /// A static reference field's value (an object address, 0 for null).
    fn static_object(&mut self, class_name: &str, field: &str) -> Result<u64, MemError> {
        let class = self.class(class_name)?;
        let f = self.field(class, field)?;
        if !f.is_static {
            return Err(MemError::NotFound(format!("{class_name}.{field} isn't static")));
        }
        let data = self.static_data(class)?;
        if data == 0 {
            return Ok(0);
        }
        self.r.ptr(data + f.offset as u64)
    }

    fn object_class(&self, obj: u64) -> Result<u64, MemError> {
        self.r.ptr(self.r.ptr(obj)?)
    }

    /// An instance field's address inside `obj`.
    fn field_addr(&self, obj: u64, field: &str) -> Result<u64, MemError> {
        let class = self.object_class(obj)?;
        let f = self.field(class, field)?;
        Ok(obj + f.offset as u64)
    }

    /// `List<int>` (or a list of an int enum) as a Vec.
    fn int_list(&self, list: u64) -> Result<Vec<i32>, MemError> {
        if list == 0 {
            return Ok(Vec::new());
        }
        let size = self.r.i32(self.field_addr(list, "_size")?)?.clamp(0, 1024) as u64;
        let items = self.r.ptr(self.field_addr(list, "_items")?)?;
        if items == 0 || size == 0 {
            return Ok(Vec::new());
        }
        let len = self.r.ptr(items + off::ARRAY_LENGTH)?;
        let n = size.min(len);
        (0..n).map(|i| self.r.i32(items + off::ARRAY_DATA + i * 4)).collect()
    }

    /// Object reference stored in `obj.field` (0 for null).
    fn obj_ptr(&self, obj: u64, field: &str) -> Result<u64, MemError> {
        if obj == 0 {
            return Ok(0);
        }
        self.r.ptr(self.field_addr(obj, field)?)
    }

    fn obj_i32(&self, obj: u64, field: &str) -> Result<i32, MemError> {
        self.r.i32(self.field_addr(obj, field)?)
    }

    fn obj_bool(&self, obj: u64, field: &str) -> Result<bool, MemError> {
        Ok(self.r.u8(self.field_addr(obj, field)?)? != 0)
    }

    /// A managed `System.String`.
    fn string(&self, s: u64) -> Result<String, MemError> {
        if s == 0 {
            return Ok(String::new());
        }
        let len = self.r.i32(s + 16)?.clamp(0, 512) as usize;
        let mut buf = vec![0u8; len * 2];
        self.r.mem.read(s + 20, &mut buf).map_err(|e| MemError::Read(s + 20, e))?;
        let units: Vec<u16> = buf.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        Ok(String::from_utf16_lossy(&units))
    }

    /// Element size of a managed array (from its class).
    fn array_elem_size(&self, arr: u64) -> Result<u64, MemError> {
        let class = self.object_class(arr)?;
        Ok(self.r.i32(class + self.runtime.at(off::CLASS_SIZES))?.clamp(1, 256) as u64)
    }

    /// Hearthstone's `Map<int, T>` (keySlots / valueSlots / count) as
    /// (key, value pointer) pairs.
    fn int_map(&self, map: u64) -> Result<Vec<(i32, u64)>, MemError> {
        if map == 0 {
            return Ok(Vec::new());
        }
        let count = self.obj_i32(map, "count")?.clamp(0, 256) as u64;
        let keys = self.obj_ptr(map, "keySlots")?;
        let values = self.obj_ptr(map, "valueSlots")?;
        if keys == 0 || values == 0 {
            return Ok(Vec::new());
        }
        let kn = self.r.ptr(keys + off::ARRAY_LENGTH)?;
        let vn = self.r.ptr(values + off::ARRAY_LENGTH)?;
        let mut out = Vec::new();
        for i in 0..count.min(kn).min(vn) {
            let k = self.r.i32(keys + off::ARRAY_DATA + i * 4)?;
            let v = self.r.ptr(values + off::ARRAY_DATA + i * 8)?;
            out.push((k, v));
        }
        Ok(out)
    }

    /// Tag value from an entity's `m_tags.m_values` (a Dictionary<int,int>).
    fn entity_tag(&self, entity: u64, tag: i32) -> Result<Option<i32>, MemError> {
        let tags = self.obj_ptr(entity, "m_tags")?;
        let values = self.obj_ptr(tags, "m_values")?;
        if values == 0 {
            return Ok(None);
        }
        let count = self.obj_i32(values, "_count")?.clamp(0, 4096) as u64;
        let entries = self.obj_ptr(values, "_entries")?;
        if entries == 0 {
            return Ok(None);
        }
        let size = self.array_elem_size(entries)?;
        if size != 16 {
            return Err(MemError::NotFound(format!("tag entries are {size} bytes, expected 16")));
        }
        let n = self.r.ptr(entries + off::ARRAY_LENGTH)?;
        for i in 0..count.min(n) {
            let e = entries + off::ARRAY_DATA + i * 16;
            if self.r.i32(e + 8)? == tag {
                return Ok(Some(self.r.i32(e + 12)?));
            }
        }
        Ok(None)
    }

    /// A game service by type name (Hearthstone's service locator).
    fn service(&mut self, name: &str) -> Result<u64, MemError> {
        let builders = self.static_object("HearthstoneJobs", "s_dependencyBuilder")?;
        let first = self.ref_list(builders)?.into_iter().next().unwrap_or(0);
        let locator = self.obj_ptr(first, "m_serviceLocator")?;
        let services = self.obj_ptr(locator, "m_services")?;
        if services == 0 {
            return Ok(0);
        }
        let count = self.obj_i32(services, "_count")?.clamp(0, 4096) as u64;
        let entries = self.obj_ptr(services, "_entries")?;
        if entries == 0 {
            return Ok(0);
        }
        let size = self.array_elem_size(entries)?;
        if size != 24 {
            return Err(MemError::NotFound(format!("service entries are {size} bytes, expected 24")));
        }
        let n = self.r.ptr(entries + off::ARRAY_LENGTH)?;
        for i in 0..count.min(n) {
            let info = self.r.ptr(entries + off::ARRAY_DATA + i * 24 + 16)?;
            if info == 0 {
                continue;
            }
            let ty = self.string(self.obj_ptr(info, "<ServiceTypeName>k__BackingField")?)?;
            if ty == name {
                return self.obj_ptr(info, "<Service>k__BackingField");
            }
        }
        Ok(0)
    }

    /// Every player's name in the current game, by player id.
    pub fn player_names(&mut self) -> Result<Vec<(i32, String)>, MemError> {
        let gs = self.static_object("GameState", "s_instance")?;
        if gs == 0 {
            return Ok(Vec::new());
        }
        let map = self.obj_ptr(gs, "m_playerInfoMap")?;
        let mut out = Vec::new();
        for (id, info) in self.int_map(map)? {
            if info == 0 {
                continue;
            }
            let name = self.string(self.obj_ptr(info, "m_name")?)?;
            if !name.is_empty() {
                out.push((id, name));
            }
        }
        // Names the game has shown (filled for everyone in the lobby).
        let shown: Vec<(i32, String)> = (|| -> Result<Vec<(i32, String)>, MemError> {
            let mgr = self.service("GameMgr")?;
            let map = self.obj_ptr(mgr, "m_lastDisplayedPlayerNames")?;
            let mut v = Vec::new();
            for (id, s) in self.int_map(map)? {
                let name = self.string(s)?;
                if !name.is_empty() {
                    v.push((id, name));
                }
            }
            Ok(v)
        })()
        .unwrap_or_else(|e| {
            debug!("Memory: shown names: {e}");
            Vec::new()
        });
        for (id, name) in shown {
            if !out.iter().any(|(i, _)| *i == id) {
                out.push((id, name));
            }
        }
        out.sort();
        Ok(out)
    }

    /// The rating after the game, once the game has ended (else None).
    pub fn new_rating(&mut self) -> Result<Option<i32>, MemError> {
        let gs = self.static_object("GameState", "s_instance")?;
        if gs == 0 {
            return Ok(None);
        }
        let ge = self.obj_ptr(gs, "m_gameEntity")?;
        let rc = self.obj_ptr(ge, "<RatingChangeData>k__BackingField")?;
        if rc == 0 {
            return Ok(None);
        }
        let v = self.obj_i32(rc, "_NewRating")?;
        Ok((v > 0).then_some(v))
    }

    /// Reads a 64-bit signed integer field on a managed object.
    fn obj_i64(&self, obj: u64, field: &str) -> Result<i64, MemError> {
        Ok(self.r.ptr(self.field_addr(obj, field)?)? as i64)
    }

    /// Selected deck ID on the Play / Friendly deck-picker screen (`DeckPickerTrayDisplay`).
    pub fn selected_deck_id(&mut self) -> Result<Option<i64>, MemError> {
        let tray = self.static_object("DeckPickerTrayDisplay", "s_instance")?;
        if tray == 0 {
            return Ok(None);
        }
        // Primary path: m_selectedCustomDeckBox -> m_deckID (CollectionDeckBoxVisual)
        if let Ok(box_ptr) = self.obj_ptr(tray, "m_selectedCustomDeckBox")
            && box_ptr != 0
        {
            if let Ok(id) = self.obj_i64(box_ptr, "m_deckID")
                && id > 0
            {
                return Ok(Some(id));
            }
            if let Ok(deck_ptr) = self.obj_ptr(box_ptr, "m_collectionDeck")
                && deck_ptr != 0
                && let Ok(id) = self.obj_i64(deck_ptr, "ID")
                && id > 0
            {
                return Ok(Some(id));
            }
        }
        // Fallback path: m_selectedCustomDeckID or m_selectedDeckID directly on tray
        for field in ["m_selectedCustomDeckID", "m_selectedDeckID"] {
            if let Ok(id) = self.obj_i64(tray, field)
                && id > 0
            {
                return Ok(Some(id));
            }
        }
        Ok(None)
    }

    /// The screen the game is on (`SceneMgr.Mode`: 4 = in a game, 5 = Play/Tournament,
    /// 8 = Friendly, 15 = Battlegrounds menu).
    pub fn scene(&mut self) -> Result<Option<i32>, MemError> {
        let mgr = self.static_object("SceneMgr", "s_instance")?;
        if mgr == 0 {
            return Ok(None);
        }
        Ok(Some(self.obj_i32(mgr, "m_mode")?))
    }

    /// `List<T>` of object references.
    fn ref_list(&self, list: u64) -> Result<Vec<u64>, MemError> {
        if list == 0 {
            return Ok(Vec::new());
        }
        let size = self.obj_i32(list, "_size")?.clamp(0, 64) as u64;
        let items = self.obj_ptr(list, "_items")?;
        if items == 0 {
            return Ok(Vec::new());
        }
        let n = self.r.ptr(items + off::ARRAY_LENGTH)?;
        (0..size.min(n)).map(|i| self.r.ptr(items + off::ARRAY_DATA + i * 8)).collect()
    }

    /// The leaderboard as the game shows it: (player id, place 1-8).
    pub fn leaderboard(&mut self) -> Result<Vec<(i32, i32)>, MemError> {
        let mgr = self.static_object("PlayerLeaderboardManager", "s_instance")?;
        if mgr == 0 {
            return Ok(Vec::new());
        }
        // Current clients group the tiles by team (Duos); older ones keep
        // a flat list.
        let tiles = match self.obj_ptr(mgr, "m_playerTiles") {
            Ok(list) => self.ref_list(list)?,
            Err(_) => {
                let mut all = Vec::new();
                for team in self.ref_list(self.obj_ptr(mgr, "m_teams")?)? {
                    if team != 0 {
                        all.extend(self.ref_list(self.obj_ptr(team, "m_playerLeaderboardCards")?)?);
                    }
                }
                all
            }
        };
        let mut out = Vec::new();
        for tile in tiles {
            if tile == 0 {
                continue;
            }
            let entity = self.obj_ptr(tile, "m_entity")?;
            if entity == 0 {
                continue;
            }
            let Some(id) = self.entity_tag(entity, 30)? else { continue };
            let place = self.obj_i32(entity, "m_realTimePlayerLeaderboardPlace")?;
            if (1..=8).contains(&place) {
                out.push((id, place));
            }
        }
        out.sort();
        Ok(out)
    }

    /// Player id of the leaderboard portrait under the mouse.
    pub fn hovered_player(&mut self) -> Result<Option<i32>, MemError> {
        let mgr = self.static_object("PlayerLeaderboardManager", "s_instance")?;
        if mgr == 0 {
            return Ok(None);
        }
        let tile = self.obj_ptr(mgr, "m_currentlyMousedOverTile")?;
        if tile == 0 {
            return Ok(None);
        }
        let mut entity = self.obj_ptr(tile, "m_playerHeroEntity").unwrap_or(0);
        if entity == 0 {
            entity = self.obj_ptr(tile, "m_entity")?;
        }
        if entity == 0 {
            return Ok(None);
        }
        self.entity_tag(entity, 30) // PLAYER_ID
    }

    /// The lobby's tribes (Hearthstone race ids), empty outside a game.
    pub fn available_races(&mut self) -> Result<Vec<i32>, MemError> {
        let gs = self.static_object("GameState", "s_instance")?;
        if gs == 0 {
            return Ok(Vec::new());
        }
        let list = self.r.ptr(self.field_addr(gs, "m_availableRacesInBattlegroundsExcludingAmalgam")?)?;
        self.int_list(list)
    }

    /// Active Arena draft offers (`DraftDisplay.s_instance` + `DraftManager`),
    /// supporting Classic Arena, Underground Arena, Legendary Buckets, and Redrafting.
    pub fn arena_draft(&mut self) -> Result<Option<ArenaDraftSnapshot>, MemError> {
        // DraftMode enum: 2 = DRAFTING, 3 = ACTIVE_DRAFT_DECK, 5 = REDRAFTING
        const DRAFT_MODE_DRAFTING: i32 = 2;
        const DRAFT_MODE_ACTIVE_DRAFT_DECK: i32 = 3;
        const DRAFT_MODE_REDRAFTING: i32 = 5;
        // DraftSlotType enum: 1 = CARD, 2 = HERO, 3 = HERO_POWER
        const SLOT_CARD: i32 = 1;
        const SLOT_HERO: i32 = 2;
        const SLOT_HERO_POWER: i32 = 3;

        let display = match self.static_object("DraftDisplay", "s_instance") {
            Ok(p) if p != 0 => p,
            _ => return Ok(None),
        };
        let mode = self.obj_i32(display, "m_currentMode").unwrap_or(0);
        if mode != DRAFT_MODE_DRAFTING
            && mode != DRAFT_MODE_REDRAFTING
            && mode != DRAFT_MODE_ACTIVE_DRAFT_DECK
        {
            return Ok(None);
        }
        let redrafting = mode == DRAFT_MODE_REDRAFTING;

        // Avoid floating badges over the expanded Legendary Bucket details popup.
        if let Ok(popup) = self.obj_ptr(display, "m_packageCardsPopup")
            && popup != 0
            && let Ok(ctrl) = self.obj_ptr(popup, "m_chooseButtonVisualController")
            && ctrl != 0
            && self.obj_bool(ctrl, "m_enabledInternally").unwrap_or(false)
        {
            return Ok(None);
        }

        let dm = match self.service("DraftManager") {
            Ok(p) if p != 0 => p,
            _ => return Ok(None),
        };

        let underground = self.obj_bool(dm, "m_undergroundActive").unwrap_or(false);
        let slot_type = if redrafting {
            SLOT_CARD
        } else if mode == DRAFT_MODE_ACTIVE_DRAFT_DECK {
            0
        } else if underground {
            self.obj_i32(dm, "m_currentUndergroundSlotType").unwrap_or(0)
        } else {
            self.obj_i32(dm, "m_currentSlotType").unwrap_or(0)
        };
        let step_opt = match slot_type {
            SLOT_HERO => Some(ArenaDraftStep::Hero),
            SLOT_HERO_POWER => Some(ArenaDraftStep::HeroPower),
            SLOT_CARD => Some(ArenaDraftStep::Card),
            _ => None,
        };

        let pick_number = if underground {
            self.obj_i32(dm, "m_currentUndergroundSlot").unwrap_or(0)
        } else {
            self.obj_i32(dm, "m_currentSlot").unwrap_or(0)
        };

        let draft_deck = if underground {
            self.obj_ptr(dm, "m_undergroundDraftDeck").unwrap_or(0)
        } else {
            self.obj_ptr(dm, "m_draftDeck").unwrap_or(0)
        };
        let hero_card_id = if draft_deck != 0 {
            self.obj_ptr(draft_deck, "<HeroCardID>k__BackingField")
                .ok()
                .filter(|&p| p != 0)
                .and_then(|p| self.string(p).ok())
                .filter(|s| !s.is_empty())
        } else {
            None
        };

        let mut drafted_deck = Vec::new();
        if draft_deck != 0 {
            self.append_deck_slot_cards(draft_deck, &mut drafted_deck);
        }
        if underground
            && (redrafting || mode == DRAFT_MODE_ACTIVE_DRAFT_DECK)
            && let Ok(redraft_deck) = self.obj_ptr(dm, "m_undergroundRedraftDeck")
            && redraft_deck != 0
            && redraft_deck != draft_deck
        {
            self.append_deck_slot_cards(redraft_deck, &mut drafted_deck);
        }

        let choices_ptr = self.obj_ptr(display, "m_choices").unwrap_or(0);
        let mut options = Vec::new();
        if choices_ptr != 0
            && let Ok(items) = self.ref_list(choices_ptr)
        {
            options.reserve(items.len());
            for opt in items {
                if opt == 0 {
                    continue;
                }
                let mut card_id = self
                    .obj_ptr(opt, "m_cardID")
                    .ok()
                    .filter(|&p| p != 0)
                    .and_then(|p| self.string(p).ok())
                    .unwrap_or_default();
                if card_id.is_empty()
                    && let Ok(actor) = self.obj_ptr(opt, "m_actor")
                    && actor != 0
                    && let Ok(edef) = self.obj_ptr(actor, "m_entityDef")
                    && edef != 0
                    && let Ok(cid_ptr) = self.obj_ptr(edef, "m_cardIdInternal")
                    && cid_ptr != 0
                {
                    card_id = self.string(cid_ptr).unwrap_or_default();
                }
                if card_id.is_empty() {
                    continue;
                }
                let mut package_card_ids = Vec::new();
                if let Ok(pkg_ptr) = self.obj_ptr(opt, "m_packageCardIds")
                    && pkg_ptr != 0
                    && let Ok(pkg_items) = self.ref_list(pkg_ptr)
                {
                    for s_ptr in pkg_items {
                        if s_ptr != 0
                            && let Ok(s) = self.string(s_ptr)
                            && !s.is_empty()
                        {
                            package_card_ids.push(s);
                        }
                    }
                }
                options.push(ArenaDraftOption {
                    card_id,
                    package_card_ids,
                });
            }
        }

        // Underground Arena Cut-5 screen: >30 cards in deck with no active 3-card offer.
        if options.is_empty() {
            if underground
                && (redrafting || mode == DRAFT_MODE_ACTIVE_DRAFT_DECK)
                && drafted_deck.len() > 30
            {
                return Ok(Some(ArenaDraftSnapshot {
                    underground,
                    step: ArenaDraftStep::RedraftCut,
                    pick_number,
                    redrafting: true,
                    hero_card_id,
                    drafted_deck,
                    options,
                }));
            }
            return Ok(None);
        }

        let Some(step) = step_opt else {
            return Ok(None);
        };
        Ok(Some(ArenaDraftSnapshot {
            underground,
            step,
            pick_number,
            redrafting,
            hero_card_id,
            drafted_deck,
            options,
        }))
    }

    /// Read all card IDs (repeated by copy count) from a `CollectionDeck.m_slots` list.
    fn append_deck_slot_cards(&self, deck_obj: u64, out: &mut Vec<String>) {
        let Ok(slots_ptr) = self.obj_ptr(deck_obj, "m_slots") else {
            return;
        };
        if slots_ptr == 0 {
            return;
        }
        let Ok(slots) = self.ref_list(slots_ptr) else {
            return;
        };
        for slot in slots {
            if slot == 0 {
                continue;
            }
            let Ok(cid_ptr) = self.obj_ptr(slot, "m_cardId") else {
                continue;
            };
            if cid_ptr == 0 {
                continue;
            }
            let Ok(cid) = self.string(cid_ptr) else {
                continue;
            };
            if cid.is_empty() {
                continue;
            }
            let copies = self
                .obj_ptr(slot, "m_count")
                .ok()
                .filter(|&p| p != 0)
                .and_then(|p| self.int_list(p).ok())
                .map(|counts| counts.into_iter().filter(|&c| c > 0).sum::<i32>())
                .filter(|&n| n > 0)
                .unwrap_or(1)
                .min(30) as usize;
            for _ in 0..copies {
                out.push(cid.clone());
            }
        }
    }
}

/// Finds the Hearthstone process.
pub fn find_hearthstone() -> Option<i32> {
    let dir = std::fs::read_dir("/proc").ok()?;
    for e in dir.flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|s| s.parse::<i32>().ok()) else { continue };
        let comm = std::fs::read_to_string(format!("/proc/{pid}/comm")).unwrap_or_default();
        if comm.trim().eq_ignore_ascii_case("Hearthstone.exe") {
            return Some(pid);
        }
        let cmd = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
        let first = cmd.split(|&b| b == 0).next().unwrap_or_default();
        let first = String::from_utf8_lossy(first).to_ascii_lowercase();
        if first.ends_with("hearthstone.exe") && !first.contains("launcher") {
            return Some(pid);
        }
        if first.rsplit('/').next() == Some("hearthstone.x86_64") {
            return Some(pid);
        }
    }
    None
}

const MONO_DLL: &str = "mono-2.0-bdwgc.dll";

/// Where `mono-2.0-bdwgc.dll` is loaded in the process.
fn mono_module_base(pid: i32) -> Result<u64, MemError> {
    let maps = std::fs::read_to_string(format!("/proc/{pid}/maps")).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => MemError::NotRunning,
        _ => MemError::NoAccess(e),
    })?;
    // Wine usually maps DLLs straight from the file, so the path shows.
    if let Some(b) = maps
        .lines()
        .filter(|l| l.to_ascii_lowercase().ends_with(MONO_DLL))
        .filter_map(|l| l.split('-').next().and_then(|a| u64::from_str_radix(a, 16).ok()))
        .min()
    {
        return Ok(b);
    }
    // Otherwise look for a PE image whose export table names it.
    let r = Reader { mem: ProcMemory::open(pid)? };
    for l in maps.lines() {
        let mut parts = l.split_whitespace();
        let (Some(range), Some(perms)) = (parts.next(), parts.next()) else { continue };
        if !perms.starts_with('r') {
            continue;
        }
        let Some(start) = range.split('-').next().and_then(|a| u64::from_str_radix(a, 16).ok()) else {
            continue;
        };
        if start % 0x10000 != 0 || r.u16(start).ok() != Some(0x5a4d) {
            continue;
        }
        if pe_name(&r, start).is_ok_and(|n| n.eq_ignore_ascii_case(MONO_DLL)) {
            return Ok(start);
        }
    }
    Err(MemError::NotFound(format!("{MONO_DLL} isn't loaded (game still starting?)")))
}

/// The DLL name in a PE image's export directory.
fn pe_name<M: Memory>(r: &Reader<M>, base: u64) -> Result<String, MemError> {
    let pe = base + r.u32(base + 0x3c)? as u64;
    if r.u32(pe)? != 0x4550 {
        return Err(MemError::NotFound("no PE header".into()));
    }
    let export_rva = r.u32(pe + 24 + 112)? as u64;
    if export_rva == 0 {
        return Err(MemError::NotFound("no exports".into()));
    }
    r.cstr(base + r.u32(base + export_rva + 12)? as u64, 128)
}

/// Address of an exported function of the PE module at `base`.
fn pe_export<M: Memory>(r: &Reader<M>, base: u64, wanted: &str) -> Result<u64, MemError> {
    if r.u16(base)? != 0x5a4d {
        return Err(MemError::NotFound(format!("no MZ header at {base:#x}")));
    }
    let pe = base + r.u32(base + 0x3c)? as u64;
    if r.u32(pe)? != 0x4550 {
        return Err(MemError::NotFound("no PE header".into()));
    }
    // PE32+: optional header at +24, data directories at +112; export is #0.
    let export_rva = r.u32(pe + 24 + 112)? as u64;
    if export_rva == 0 {
        return Err(MemError::NotFound("module has no exports".into()));
    }
    let ed = base + export_rva;
    let n_names = r.u32(ed + 24)? as u64;
    let functions = base + r.u32(ed + 28)? as u64;
    let names = base + r.u32(ed + 32)? as u64;
    let ordinals = base + r.u32(ed + 36)? as u64;
    for i in 0..n_names.min(100_000) {
        let name = r.cstr(base + r.u32(names + i * 4)? as u64, 128)?;
        if name == wanted {
            let ord = r.u16(ordinals + i * 2)? as u64;
            return Ok(base + r.u32(functions + ord * 4)? as u64);
        }
    }
    Err(MemError::NotFound(format!("{wanted} not exported")))
}

const MONO_SO: &str = "libmonobdwgc-2.0.so";

/// Start address and path of the native client's Mono library in a
/// `/proc/<pid>/maps` listing.
fn find_mono_so(maps: &str) -> Option<(u64, &str)> {
    maps.lines().find_map(|l| {
        // "start-end perms offset dev inode path"; the path may contain spaces.
        let path = l.get(l.find('/')?..)?;
        let mut parts = l.split_whitespace();
        let start = parts.next()?.split('-').next()?;
        let offset = parts.nth(1)?;
        if path.rsplit('/').next() != Some(MONO_SO) || u64::from_str_radix(offset, 16) != Ok(0) {
            return None;
        }
        Some((u64::from_str_radix(start, 16).ok()?, path))
    })
}

/// Value (relative to the load address) of an exported symbol in an ELF64 file.
fn elf_export(elf: &[u8], wanted: &str) -> Option<u64> {
    const SHT_DYNSYM: u64 = 11;
    let num = |at: usize, len: usize| -> Option<u64> {
        let mut b = [0u8; 8];
        b[..len].copy_from_slice(elf.get(at..at.checked_add(len)?)?);
        Some(u64::from_le_bytes(b))
    };
    if !elf.starts_with(b"\x7fELF\x02") {
        return None;
    }
    let table = num(0x28, 8)? as usize;
    let entry = num(0x3a, 2)? as usize;
    let count = num(0x3c, 2)? as usize;
    let section = |i: usize| table.checked_add(i * entry);
    for i in 0..count {
        let s = section(i)?;
        if num(s + 4, 4)? != SHT_DYNSYM {
            continue;
        }
        let symbols = num(s + 0x18, 8)? as usize;
        let size = num(s + 0x20, 8)? as usize;
        let names = num(section(num(s + 0x28, 4)? as usize)? + 0x18, 8)? as usize;
        for at in (symbols..symbols.checked_add(size)?).step_by(24) {
            let name = elf.get(names.checked_add(num(at, 4)? as usize)?..)?;
            if name.split(|&b| b == 0).next() == Some(wanted.as_bytes()) {
                return num(at + 8, 8);
            }
        }
    }
    None
}

/// Finds the game's Mono: which build it is and where
/// `mono_get_root_domain` is loaded.
fn locate_mono(pid: i32) -> Result<(Runtime, u64), MemError> {
    const WANTED: &str = "mono_get_root_domain";
    let maps = std::fs::read_to_string(format!("/proc/{pid}/maps")).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => MemError::NotRunning,
        _ => MemError::NoAccess(e),
    })?;
    if let Some((base, path)) = find_mono_so(&maps) {
        // Through the process's root, so paths inside a container resolve too.
        let elf = std::fs::read(format!("/proc/{pid}/root{path}"))
            .or_else(|_| std::fs::read(path))
            .map_err(|e| MemError::NotFound(format!("can't read {path}: {e}")))?;
        let f = elf_export(&elf, WANTED)
            .ok_or_else(|| MemError::NotFound(format!("{WANTED} not exported by {MONO_SO}")))?;
        return Ok((Runtime::Linux, base + f));
    }
    let base = mono_module_base(pid)?;
    let r = Reader { mem: ProcMemory::open(pid)? };
    Ok((Runtime::Windows, pe_export(&r, base, WANTED)?))
}

/// Attaches to the running game.
pub fn attach() -> Result<(i32, Mono<ProcMemory>), MemError> {
    let pid = find_hearthstone().ok_or(MemError::NotRunning)?;
    // Opened first: without permission this gives the helpful error.
    let mem = ProcMemory::open(pid)?;
    let (runtime, f) = locate_mono(pid)?;
    debug!("{runtime:?} mono, mono_get_root_domain at {f:#x}");
    Ok((pid, Mono::attach(mem, runtime, f)?))
}

/// Prints each step of attaching and reading (`--memory-probe`).
pub fn probe() -> i32 {
    println!("Looking for Hearthstone…");
    let Some(pid) = find_hearthstone() else {
        println!("Hearthstone isn't running. Start it, open Battlegrounds and run this again.");
        return 1;
    };
    println!("  pid {pid}");
    println!("  kernel.yama.ptrace_scope = {}", std::fs::read_to_string("/proc/sys/kernel/yama/ptrace_scope")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "?".into()));
    let mem = match ProcMemory::open(pid) {
        Ok(m) => m,
        Err(e) => {
            println!("  {e}");
            return 1;
        }
    };
    let (runtime, f) = match locate_mono(pid) {
        Ok(found) => found,
        Err(e) => {
            println!("  mono: {e}");
            return 1;
        }
    };
    println!("  {runtime:?} mono, mono_get_root_domain at {f:#x}");
    let mut mono = match Mono::attach(mem, runtime, f) {
        Ok(m) => m,
        Err(e) => {
            println!("  attach: {e}");
            return 1;
        }
    };
    println!("  Assembly-CSharp image at {:#x}", mono.image);
    match mono.class("GameState") {
        Ok(c) => println!("  GameState class at {c:#x}"),
        Err(e) => {
            println!("  {e}");
            return 1;
        }
    }
    match mono.scene() {
        Ok(s) => println!(
            "  Screen (SceneMgr mode): {s:?}  (3 = Hub, 4 = Gameplay, 5 = Collection, 7 = Play/Tournament, 8 = Friendly, 15 = BG menu)"
        ),
        Err(e) => println!("  Screen: {e}"),
    }
    match mono.selected_deck_id() {
        Ok(id) => println!("  Selected Play deck ID: {id:?}"),
        Err(e) => println!("  Selected Play deck ID: {e}"),
    }
    match mono.player_names() {
        Ok(n) if n.is_empty() => println!("  Player names: none (not in a game?)"),
        Ok(n) => {
            println!("  Player names:");
            for (id, name) in n {
                println!("    {id}: {name}");
            }
        }
        Err(e) => println!("  Player names: {e}"),
    }
    match mono.leaderboard() {
        Ok(l) => println!("  Leaderboard (player id, place): {l:?}"),
        Err(e) => println!("  Leaderboard: {e}"),
    }
    match mono.hovered_player() {
        Ok(h) => println!("  Hovered portrait: {h:?}  (hover one and run again to test)"),
        Err(e) => println!("  Hovered portrait: {e}"),
    }
    match mono.new_rating() {
        Ok(r) => println!("  Rating after the last game: {r:?}  (set once a game has ended)"),
        Err(e) => println!("  Rating after the game: {e}"),
    }
    match mono.available_races() {
        Ok(r) if r.is_empty() => {
            println!("  No tribes right now (not in a Battlegrounds game?). The reader works otherwise.");
            0
        }
        Ok(r) => {
            let names: Vec<String> = r
                .iter()
                .map(|id| match crate::services::minion_pool::Tribe::from_race_id(*id) {
                    Some(t) => t.name().to_string(),
                    None => format!("race {id}"),
                })
                .collect();
            println!("  Lobby tribes: {}", names.join(", "));
            0
        }
        Err(e) => {
            println!("  reading tribes: {e}");
            1
        }
    }
}

static STARTED: AtomicBool = AtomicBool::new(false);

/// `SceneMgr.Mode` values we care about (verified from Hearthstone `Assembly-CSharp.dll`).
pub const SCENE_GAMEPLAY: i32 = 4;
pub const SCENE_COLLECTIONMANAGER: i32 = 5;
pub const SCENE_TOURNAMENT: i32 = 7;
pub const SCENE_FRIENDLY: i32 = 8;
pub const SCENE_DRAFT: i32 = 10;
pub const SCENE_TAVERN_BRAWL: i32 = 14;
pub const SCENE_BATTLEGROUNDS_MENU: i32 = 15;

/// Active step on Hearthstone's Arena Draft screen (`DraftSlotType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArenaDraftStep {
    Hero,
    HeroPower,
    Card,
    /// Underground Arena post-redraft step: cut excess cards back down to 30.
    RedraftCut,
}

/// One offered Hero or Card slot on the Arena Draft screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArenaDraftOption {
    pub card_id: String,
    /// Additional cards bundled in a Legendary Bucket offer (empty for regular picks).
    pub package_card_ids: Vec<String>,
}

/// Live snapshot of Hearthstone's Arena Draft screen from Mono memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArenaDraftSnapshot {
    /// `true` for Underground Arena (`GT_UNDERGROUND_ARENA`), `false` for Classic Arena (`GT_ARENA`).
    pub underground: bool,
    pub step: ArenaDraftStep,
    /// 1-based draft slot index (`0` on hero pick).
    pub pick_number: i32,
    pub redrafting: bool,
    /// Chosen hero card ID (e.g. `"HERO_08"`), present after the hero is picked.
    pub hero_card_id: Option<String>,
    /// Card IDs already drafted into the current Arena deck (repeated by copy count).
    pub drafted_deck: Vec<String>,
    /// The 3 offered choices left-to-right.
    pub options: Vec<ArenaDraftOption>,
}

/// What the game's memory currently says.
#[derive(Debug, Clone, Default)]
pub struct MemView {
    /// Reading works (attached and the last reads succeeded).
    pub ok: bool,
    /// Player id -> name, for everyone in the current game.
    pub names: Vec<(i32, String)>,
    /// `SceneMgr.Mode` (see the SCENE_ constants).
    pub scene: Option<i32>,
    /// Selected deck ID (`# Deck ID:` in `Decks.log`) on the Play/Friendly deck picker screen.
    pub selected_deck_id: Option<i64>,
    /// Live Arena draft choices when on the Arena Draft screen (`SCENE_DRAFT`).
    pub arena_draft: Option<ArenaDraftSnapshot>,
    /// Player id of the leaderboard portrait under the mouse.
    pub hovered: Option<i32>,
    /// (player id, leaderboard place) as the game shows it.
    pub places: Vec<(i32, i32)>,
}

static VIEW: std::sync::Mutex<MemView> = std::sync::Mutex::new(MemView {
    ok: false,
    names: Vec::new(),
    scene: None,
    selected_deck_id: None,
    arena_draft: None,
    hovered: None,
    places: Vec::new(),
});
static PREVIEW_ARENA_DRAFT: std::sync::Mutex<Option<ArenaDraftSnapshot>> =
    std::sync::Mutex::new(None);
/// Bumped when `view()` changes.
pub static VIEW_REV: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn view() -> MemView {
    VIEW.lock().map(|v| v.clone()).unwrap_or_default()
}

/// Live Arena draft snapshot (returns Preview Mode data when set, otherwise memory view).
pub fn arena_draft_view() -> Option<ArenaDraftSnapshot> {
    if let Ok(p) = PREVIEW_ARENA_DRAFT.lock()
        && let Some(snap) = p.clone()
    {
        return Some(snap);
    }
    view().arena_draft
}

/// Override the Arena draft snapshot for Overlay Preview Mode.
pub fn set_preview_arena_draft(snap: Option<ArenaDraftSnapshot>) {
    if let Ok(mut p) = PREVIEW_ARENA_DRAFT.lock() {
        *p = snap;
        VIEW_REV.fetch_add(1, Ordering::Relaxed);
    }
}

fn update_view(f: impl FnOnce(&mut MemView)) {
    if let Ok(mut v) = VIEW.lock() {
        let before = format!("{:?}", *v);
        f(&mut v);
        if format!("{:?}", *v) != before {
            VIEW_REV.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// Hovered portrait changes (player id, None when the mouse leaves).
fn hover_channel() -> &'static (async_channel::Sender<Option<i32>>, async_channel::Receiver<Option<i32>>) {
    static CH: std::sync::OnceLock<(async_channel::Sender<Option<i32>>, async_channel::Receiver<Option<i32>>)> =
        std::sync::OnceLock::new();
    CH.get_or_init(async_channel::unbounded)
}

/// Receives the hovered leaderboard portrait (player id) as it changes.
pub fn hover_receiver() -> async_channel::Receiver<Option<i32>> {
    hover_channel().1.clone()
}

/// Background thread: attaches to the game and keeps [`view`] current
/// (scene, player names, hovered portrait), hands the lobby's tribes to
/// the minion pool and the rating after each game to the session.
/// `BGT_MEMORY=0` turns it off.
pub fn start() {
    if std::env::var("BGT_MEMORY").is_ok_and(|v| v == "0") || STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::Builder::new()
        .name("hs-memory".into())
        .spawn(run)
        .ok();
}

fn run() {
    use crate::services::minion_pool::{self, Tribe};
    let mut mono: Option<(i32, Mono<ProcMemory>)> = None;
    let mut last_error = String::new();
    let mut last_races: Vec<i32> = Vec::new();
    let mut last_hover: Option<i32> = None;
    let mut last_lb_error = String::new();
    let mut last_rating_error = String::new();
    let mut last_races_error = String::new();
    let mut last_rating: Option<i32> = None;
    let mut last_scene: Option<i32> = None;
    let mut tick: u64 = 0;
    let mut next_attach = std::time::Instant::now();
    loop {
        std::thread::sleep(Duration::from_millis(100));
        tick += 1;
        if mono.as_ref().is_some_and(|(pid, _)| std::fs::metadata(format!("/proc/{pid}")).is_err()) {
            info!("Memory: Hearthstone closed");
            mono = None;
            last_scene = None;
            update_view(|v| *v = MemView::default());
        }
        if mono.is_none() {
            if std::time::Instant::now() < next_attach {
                continue;
            }
            next_attach = std::time::Instant::now() + Duration::from_secs(3);
            match attach() {
                Ok(m) => {
                    info!("Memory: attached to Hearthstone (pid {})", m.0);
                    last_error.clear();
                    mono = Some(m);
                }
                Err(e) => {
                    let msg = e.to_string();
                    if msg != last_error {
                        if matches!(e, MemError::NotRunning) {
                            debug!("Memory: {msg}");
                        } else {
                            warn!("Memory: can't attach: {msg}");
                        }
                        last_error = msg;
                    }
                    if matches!(e, MemError::NoAccess(_)) {
                        next_attach = std::time::Instant::now() + Duration::from_secs(60);
                    }
                    update_view(|v| v.ok = false);
                    continue;
                }
            }
        }
        let Some((_, m)) = mono.as_mut() else { continue };

        let result: Result<(), MemError> = (|| {
            // Scene: every 500 ms (and on first tick after attach).
            if tick % 5 == 1 || last_scene.is_none() {
                let scene = m.scene()?;
                if scene != last_scene {
                    info!("Memory: scene changed {:?} -> {:?}", last_scene, scene);
                    last_scene = scene;
                    // Leaving Gameplay guarantees any lingering BG in-game state is cleared.
                    if let Some(s) = scene
                        && s != SCENE_GAMEPLAY
                        && minion_pool::live().in_game
                    {
                        info!("Memory: left Gameplay (scene {s}) — clearing BG in-game state");
                        minion_pool::game_ended();
                    }
                }
                update_view(|v| {
                    v.scene = scene;
                    v.ok = true;
                });
            }
            // Constructed matches (Standard/Wild/Twist/Arena) use Power.log + Decks.log
            // exclusively — skip Battlegrounds-only Mono reads while in Constructed.
            if crate::ui::constructed_overlay::is_constructed_active() {
                if last_hover.take().is_some() {
                    let _ = hover_channel().0.send_blocking(None);
                    update_view(|v| v.hovered = None);
                }
                return Ok(());
            }
            let scene = view().scene;
            let in_game = match scene {
                Some(SCENE_GAMEPLAY) => true,
                Some(_) => false,
                None => minion_pool::live().in_game,
            };
            // Selected deck on Play / Friendly / Brawl deck picker screen (every 300 ms).
            let on_deck_picker = matches!(
                scene,
                Some(SCENE_TOURNAMENT | SCENE_FRIENDLY | SCENE_TAVERN_BRAWL)
            );
            if on_deck_picker && !in_game {
                if tick % 3 == 1 {
                    let sel = m.selected_deck_id().unwrap_or(None);
                    if view().selected_deck_id != sel {
                        info!("Memory: selected Play deck_id = {:?}", sel);
                        update_view(|v| v.selected_deck_id = sel);
                    }
                }
            } else if view().selected_deck_id.is_some() {
                update_view(|v| v.selected_deck_id = None);
            }

            // Arena Draft screen (Hero pick, Legendary bucket, Card pick, Redraft): every 300 ms.
            if scene == Some(SCENE_DRAFT) && !in_game {
                if tick % 3 == 1 {
                    let draft = m.arena_draft().unwrap_or(None);
                    if view().arena_draft != draft {
                        debug!("Memory: arena draft updated = {:?}", draft);
                        update_view(|v| v.arena_draft = draft);
                    }
                }
            } else if view().arena_draft.is_some() {
                update_view(|v| v.arena_draft = None);
            }

            if !in_game {
                if last_hover.take().is_some() {
                    let _ = hover_channel().0.send_blocking(None);
                    update_view(|v| v.hovered = None);
                }
            } else {
                // Hovered portrait: every 100 ms.
                let h = m.hovered_player().unwrap_or(None);
                if h != last_hover {
                    last_hover = h;
                    update_view(|v| v.hovered = h);
                    let _ = hover_channel().0.send_blocking(h);
                }
                // Leaderboard places: every second.
                if tick % 10 == 3 {
                    match m.leaderboard() {
                        Ok(places) => {
                            if !places.is_empty() && view().places != places {
                                info!("Memory: leaderboard (player id, place) {:?}", places);
                                update_view(|v| v.places = places);
                            }
                        }
                        Err(e) => {
                            let msg = format!("Memory: leaderboard: {e}");
                            if msg != last_lb_error {
                                debug!("{msg}");
                                last_lb_error = msg;
                            }
                        }
                    }
                }
                // Names and tribes: every 3 s.
                if tick % 30 == 5 {
                    let names = m.player_names()?;
                    if !names.is_empty() && view().names != names {
                        info!("Memory: player names {:?}", names);
                        update_view(|v| v.names = names);
                    }
                    match m.available_races() {
                        Ok(races) => {
                            if races != last_races {
                                info!("Memory: lobby races {:?}", races);
                                last_races = races.clone();
                            }
                            let tribes: Vec<Tribe> = races
                                .iter()
                                .filter_map(|id| Tribe::from_race_id(*id))
                                .filter(|t| *t != Tribe::All)
                                .collect();
                            if !tribes.is_empty() {
                                minion_pool::set_memory_tribes(tribes);
                            }
                        }
                        Err(e) => {
                            let msg = format!("Memory: available_races: {e}");
                            if msg != last_races_error {
                                debug!("{msg}");
                                last_races_error = msg;
                            }
                        }
                    }
                }
            }
            // Battlegrounds rating after the game: every 2 s while a BG game is on or
            // in the BG menu. Non-fatal if Blizzard renamed/removed the backing field
            // or if the current GameEntity is not a Battlegrounds game.
            if tick % 20 == 7 && (in_game || scene == Some(SCENE_BATTLEGROUNDS_MENU)) {
                match m.new_rating() {
                    Ok(Some(r)) => {
                        if last_rating != Some(r) {
                            info!("Memory: rating after the game {r}");
                            crate::services::session::record_menu_rating(r as u32);
                            last_rating = Some(r);
                        }
                    }
                    Ok(None) => {}
                    Err(e) => {
                        let msg = format!("Memory: new_rating unavailable: {e}");
                        if msg != last_rating_error {
                            debug!("{msg}");
                            last_rating_error = msg;
                        }
                    }
                }
            }
            Ok(())
        })();
        if let Err(e) = result {
            let msg = e.to_string();
            if msg != last_error {
                warn!("Memory: read failed: {msg}");
                last_error = msg;
            }
            update_view(|v| v.ok = false);
            // Re-attach (the game may have reloaded).
            mono = None;
            next_attach = std::time::Instant::now() + Duration::from_secs(3);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Sparse fake memory.
    #[derive(Default)]
    struct Fake {
        bytes: RefCell<HashMap<u64, u8>>,
    }
    impl Fake {
        fn put(&self, addr: u64, data: &[u8]) {
            let mut b = self.bytes.borrow_mut();
            for (i, v) in data.iter().enumerate() {
                b.insert(addr + i as u64, *v);
            }
        }
        fn p(&self, addr: u64, v: u64) {
            self.put(addr, &v.to_le_bytes());
        }
        fn i(&self, addr: u64, v: i32) {
            self.put(addr, &v.to_le_bytes());
        }
        fn s(&self, addr: u64, s: &str) {
            self.put(addr, s.as_bytes());
            self.put(addr + s.len() as u64, &[0]);
        }
    }
    impl Memory for Fake {
        fn read(&self, addr: u64, buf: &mut [u8]) -> io::Result<()> {
            let b = self.bytes.borrow();
            for (i, out) in buf.iter_mut().enumerate() {
                *out = *b.get(&(addr + i as u64)).unwrap_or(&0);
            }
            Ok(())
        }
    }
    impl Memory for std::rc::Rc<Fake> {
        fn read(&self, addr: u64, buf: &mut [u8]) -> io::Result<()> {
            (**self).read(addr, buf)
        }
    }

    #[test]
    fn reads_own_memory_through_proc() {
        static MARK: u64 = 0x1122_3344_5566_7788;
        let pid = std::process::id() as i32;
        let r = Reader { mem: ProcMemory::open(pid).unwrap() };
        assert_eq!(r.ptr(&MARK as *const u64 as u64).unwrap(), MARK);
    }

    /// A small fake Mono heap: classes with fields, objects, arrays.
    struct Heap {
        m: std::rc::Rc<Fake>,
        next: std::cell::Cell<u64>,
        ty_inst: u64,
    }
    impl Heap {
        fn new() -> Self {
            let h = Heap { m: std::rc::Rc::new(Fake::default()), next: std::cell::Cell::new(0x4000_0000), ty_inst: 0 };
            let t = h.alloc(16);
            h.m.i(t + 8, 0);
            Heap { ty_inst: t, ..h }
        }
        fn alloc(&self, n: u64) -> u64 {
            let a = self.next.get();
            self.next.set(a + ((n + 0xff) & !0xff) + 0x100);
            a
        }
        fn cstr(&self, s: &str) -> u64 {
            let a = self.alloc(s.len() as u64 + 1);
            self.m.s(a, s);
            a
        }
        /// A class with instance fields at the given offsets; returns (class, vtable).
        fn class(&self, fields: &[(&str, i32)], elem_size: i32) -> (u64, u64) {
            let c = self.alloc(300);
            let f = self.alloc(32 * fields.len() as u64 + 32);
            self.m.p(c + off::CLASS_FIELDS, f);
            self.m.i(c + off::CLASS_FIELD_COUNT, fields.len() as i32);
            self.m.i(c + off::CLASS_SIZES, elem_size);
            for (i, (n, o)) in fields.iter().enumerate() {
                let at = f + 32 * i as u64;
                self.m.p(at, self.ty_inst);
                self.m.p(at + 8, self.cstr(n));
                self.m.i(at + 24, *o);
            }
            let vt = self.alloc(16);
            self.m.p(vt, c);
            (c, vt)
        }
        fn obj(&self, vt: u64, size: u64) -> u64 {
            let o = self.alloc(size);
            self.m.p(o, vt);
            o
        }
        fn mstring(&self, vt: u64, s: &str) -> u64 {
            let o = self.obj(vt, 20 + 2 * s.len() as u64);
            self.m.i(o + 16, s.encode_utf16().count() as i32);
            for (i, u) in s.encode_utf16().enumerate() {
                self.m.put(o + 20 + 2 * i as u64, &u.to_le_bytes());
            }
            o
        }
    }

    #[test]
    fn reads_maps_strings_and_tags() {
        let h = Heap::new();
        let (_, str_vt) = h.class(&[], 0);
        let (_, int_arr_vt) = h.class(&[], 4);
        let (_, ref_arr_vt) = h.class(&[], 8);
        let (_, entry_arr_vt) = h.class(&[], 16);
        let (_, map_vt) = h.class(&[("keySlots", 16), ("valueSlots", 24), ("count", 32)], 0);
        let (_, info_vt) = h.class(&[("m_name", 16)], 0);
        // Map<int, SharedPlayerInfo> with two players.
        let keys = h.obj(int_arr_vt, 64);
        let values = h.obj(ref_arr_vt, 64);
        h.m.p(keys + off::ARRAY_LENGTH, 4);
        h.m.p(values + off::ARRAY_LENGTH, 4);
        for (i, (id, name)) in [(3, "Snebben"), (7, "Леший")].iter().enumerate() {
            h.m.i(keys + off::ARRAY_DATA + 4 * i as u64, *id);
            let info = h.obj(info_vt, 32);
            h.m.p(info + 16, h.mstring(str_vt, name));
            h.m.p(values + off::ARRAY_DATA + 8 * i as u64, info);
        }
        let map = h.obj(map_vt, 40);
        h.m.p(map + 16, keys);
        h.m.p(map + 24, values);
        h.m.i(map + 32, 2);
        // Entity with tags {30: 5}.
        let (_, dict_vt) = h.class(&[("_entries", 16), ("_count", 24)], 0);
        let (_, tags_vt) = h.class(&[("m_values", 16)], 0);
        let (_, ent_vt) = h.class(&[("m_tags", 16)], 0);
        let entries = h.obj(entry_arr_vt, 32 + 48);
        h.m.p(entries + off::ARRAY_LENGTH, 3);
        h.m.i(entries + off::ARRAY_DATA + 8, 49);
        h.m.i(entries + off::ARRAY_DATA + 12, 1);
        h.m.i(entries + off::ARRAY_DATA + 16 + 8, 30);
        h.m.i(entries + off::ARRAY_DATA + 16 + 12, 5);
        let dict = h.obj(dict_vt, 32);
        h.m.p(dict + 16, entries);
        h.m.i(dict + 24, 2);
        let tags = h.obj(tags_vt, 24);
        h.m.p(tags + 16, dict);
        let ent = h.obj(ent_vt, 24);
        h.m.p(ent + 16, tags);

        let mono = Mono {
            r: Reader { mem: h.m.clone() },
            runtime: Runtime::Windows,
            image: 0,
            classes: HashMap::new(),
            field_cache: std::cell::RefCell::new(HashMap::new()),
        };
        let pairs = mono.int_map(map).unwrap();
        let names: Vec<(i32, String)> = pairs
            .iter()
            .map(|(k, v)| (*k, mono.string(mono.obj_ptr(*v, "m_name").unwrap()).unwrap()))
            .collect();
        assert_eq!(names, vec![(3, "Snebben".to_string()), (7, "Леший".to_string())]);
        assert_eq!(mono.entity_tag(ent, 30).unwrap(), Some(5));
        assert_eq!(mono.entity_tag(ent, 31).unwrap(), None);
    }

    /// Builds the Mono structures the reader walks and checks it finds the
    /// races list.
    fn walk_to_available_races(rt: Runtime) {
        let m = std::rc::Rc::new(Fake::default());
        // PE module with one export.
        let base = 0x1000_0000;
        m.put(base, &[0x4d, 0x5a]);
        m.i(base + 0x3c, 0x80);
        m.i(base + 0x80, 0x4550);
        m.i(base + 0x80 + 24 + 112, 0x2000); // export dir RVA
        let ed = base + 0x2000;
        m.i(ed + 24, 1);
        m.i(ed + 28, 0x2100);
        m.i(ed + 32, 0x2200);
        m.i(ed + 36, 0x2300);
        m.i(base + 0x2100, 0x3000); // function RVA
        m.i(base + 0x2200, 0x2400); // name RVA
        m.s(base + 0x2400, "mono_get_root_domain");
        m.put(base + 0x2300, &0u16.to_le_bytes());
        // mov rax,[rip+disp]; disp points at 0x1000_5000
        let f = base + 0x3000;
        m.put(f, &[0x48, 0x8b, 0x05]);
        m.i(f + 3, (0x1000_5000u64 - (f + 7)) as i32);
        let domain = 0x2000_0000;
        m.p(0x1000_5000, domain);
        // Assembly list: mscorlib, then Assembly-CSharp.
        let (n1, n2, a1, a2, image) = (0x2100_0000, 0x2100_0100, 0x2200_0000, 0x2200_1000, 0x2300_0000);
        m.p(domain + rt.at(off::DOMAIN_ASSEMBLIES), n1);
        m.p(n1, a1);
        m.p(n1 + 8, n2);
        m.p(n2, a2);
        m.p(a1 + off::ASSEMBLY_NAME, 0x2400_0000);
        m.s(0x2400_0000, "mscorlib");
        m.p(a2 + off::ASSEMBLY_NAME, 0x2400_0100);
        m.s(0x2400_0100, "Assembly-CSharp");
        m.p(a2 + off::ASSEMBLY_IMAGE, image);
        // Class cache with GameState and List`1 (chained in one bucket).
        let (table, gs_class, list_def, list_inst) = (0x2500_0000, 0x2600_0000, 0x2600_1000, 0x2600_2000);
        m.i(image + off::IMAGE_CLASS_CACHE + off::HASH_SIZE, 2);
        m.p(image + off::IMAGE_CLASS_CACHE + off::HASH_TABLE, table);
        m.p(table + 8, list_def);
        m.p(list_def + rt.at(off::CLASS_NEXT_CACHE), gs_class);
        let name = |addr: u64, class: u64, n: &str| {
            m.p(class + rt.at(off::CLASS_NAME), addr);
            m.s(addr, n);
        };
        name(0x2700_0000, gs_class, "GameState");
        name(0x2700_0100, list_def, "List`1");
        // GameState fields: static s_instance @0, instance races @0x40.
        let (gs_fields, ty_static, ty_inst) = (0x2800_0000, 0x2900_0000, 0x2900_0100);
        m.p(gs_class + rt.at(off::CLASS_FIELDS), gs_fields);
        m.i(gs_class + rt.at(off::CLASS_FIELD_COUNT), 2);
        m.i(ty_static + 8, TYPE_ATTR_STATIC as i32);
        m.i(ty_inst + 8, 0);
        let field = |at: u64, ty: u64, name_at: u64, n: &str, offset: i32| {
            m.p(at, ty);
            m.p(at + 8, name_at);
            m.s(name_at, n);
            m.i(at + 24, offset);
        };
        field(gs_fields, ty_static, 0x2a00_0000, "s_instance", 0);
        field(gs_fields + 32, ty_inst, 0x2a00_0100, "m_availableRacesInBattlegroundsExcludingAmalgam", 0x40);
        // Static data via runtime info -> vtable.
        let (info, vtable, statics) = (0x2b00_0000, 0x2b00_1000, 0x2b00_2000);
        m.p(gs_class + rt.at(off::CLASS_RUNTIME_INFO), info);
        m.p(info + off::RUNTIME_INFO_VTABLES, vtable);
        m.i(gs_class + rt.at(off::CLASS_VTABLE_SIZE), 3);
        m.p(vtable + off::VTABLE_STATIC_DATA + 3 * 8, statics);
        // GameState object, its class via vtable.
        let (gs_obj, gs_vt) = (0x3000_0000, 0x3000_1000);
        m.p(statics, gs_obj);
        m.p(gs_obj, gs_vt);
        m.p(gs_vt, gs_class);
        // List<TAG_RACE> object: generic instance -> definition with fields.
        let (list_obj, list_vt, gclass, list_fields, items) =
            (0x3100_0000, 0x3100_1000, 0x3100_2000, 0x3100_3000, 0x3100_4000);
        m.p(gs_obj + 0x40, list_obj);
        m.p(list_obj, list_vt);
        m.p(list_vt, list_inst);
        m.put(list_inst + off::CLASS_KIND, &[KIND_GINST]);
        m.p(list_inst + rt.at(off::CLASS_GENERIC_CLASS), gclass);
        m.p(gclass, list_def);
        m.p(list_def + rt.at(off::CLASS_FIELDS), list_fields);
        m.i(list_def + rt.at(off::CLASS_FIELD_COUNT), 2);
        field(list_fields, ty_inst, 0x2a00_0200, "_items", 16);
        field(list_fields + 32, ty_inst, 0x2a00_0300, "_size", 24);
        m.p(list_obj + 16, items);
        m.i(list_obj + 24, 5);
        m.p(items + off::ARRAY_LENGTH, 8);
        for (i, race) in [14, 17, 20, 23, 126].iter().enumerate() {
            m.i(items + off::ARRAY_DATA + i as u64 * 4, *race);
        }

        m.i(ed + 12, 0x2500);
        m.s(base + 0x2500, "mono-2.0-bdwgc.dll");
        let r = Reader { mem: m.clone() };
        assert_eq!(pe_name(&r, base).unwrap(), "mono-2.0-bdwgc.dll");
        let fun = pe_export(&r, base, "mono_get_root_domain").unwrap();
        assert_eq!(fun, f);
        let mut mono = Mono::attach(m.clone(), rt, fun).unwrap();
        assert_eq!(mono.image, image);
        assert_eq!(mono.available_races().unwrap(), vec![14, 17, 20, 23, 126]);
    }

    #[test]
    fn walks_mono_of_the_windows_client() {
        walk_to_available_races(Runtime::Windows);
    }

    #[test]
    fn walks_mono_of_the_native_client() {
        walk_to_available_races(Runtime::Linux);
    }

    #[test]
    fn finds_native_mono_in_maps() {
        let maps = "\
5000-6000 r--p 00000000 00:00 1 /games/hs/Bin/Hearthstone.x86_64
7f10-7f20 r--p 00000000 08:02 2 /games/my hs/libmonobdwgc-2.0.so
7f20-7f30 r-xp 00010000 08:02 2 /games/my hs/libmonobdwgc-2.0.so
7f40-7f50 rw-p 00000000 00:00 0
";
        assert_eq!(find_mono_so(maps), Some((0x7f10, "/games/my hs/libmonobdwgc-2.0.so")));
        assert_eq!(find_mono_so("7f40-7f50 rw-p 00000000 00:00 0\n"), None);
    }

    #[test]
    fn finds_elf_exports() {
        // Header, three section headers (null, .dynsym, .dynstr), symbols, names.
        let mut e = vec![0u8; 0x300];
        let mut put = |at: usize, v: u64, len: usize| e[at..at + len].copy_from_slice(&v.to_le_bytes()[..len]);
        put(0x28, 0x40, 8);
        put(0x3a, 64, 2);
        put(0x3c, 3, 2);
        put(0x80 + 4, 11, 4);
        put(0x80 + 0x18, 0x200, 8);
        put(0x80 + 0x20, 48, 8);
        put(0x80 + 0x28, 2, 4);
        put(0xc0 + 0x18, 0x280, 8);
        put(0x200 + 24, 1, 4);
        put(0x200 + 24 + 8, 0x16_e369, 8);
        e[..5].copy_from_slice(b"\x7fELF\x02");
        e[0x281..0x285].copy_from_slice(b"mono");
        assert_eq!(elf_export(&e, "mono"), Some(0x16_e369));
        assert_eq!(elf_export(&e, "other"), None);
        assert_eq!(elf_export(&e[..0x210], "mono"), None);
        assert_eq!(elf_export(b"MZ", "mono"), None);
    }
}
