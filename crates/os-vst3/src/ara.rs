// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! The host's side of ARA 2 for VST 3 plug-ins (Audio Random Access, <https://github.com/Celemony/ARA_API>, Apache 2.0):
//! an instance bound to a document of its own, which holds the audio clips of its mixer track (`os_host::ara::Doc`).
//!
//! The document has one musical context (the project's tempo), one region sequence (the track), an audio source with one
//! modification for each file, and a playback region for each clip. Clips cut from one take share its edits.

use std::collections::HashMap;
use std::ffi::{c_char, CStr, CString};
use std::sync::{Arc, Mutex, OnceLock};

use os_host::ara::{Archive as Saved, Doc, Region, Request, Source, State};
use vst3_sys as vst3_com;
use vst3_sys::base::IUnknown;
use vst3_sys::{c_void, com_interface};

/// The factory's category for the class that says a plug-in works through ARA; it has the plug-in's name.
pub const FACTORY_CATEGORY: &str = "ARA Main Factory Class";

type Ref = *mut c_void;

#[com_interface("12814E54-A1CE-4076-82B9-681316950BD6")]
pub trait IPlugInEntryPoint: IUnknown {
    unsafe fn get_factory(&self) -> *const c_void;
    unsafe fn bind_to_document_controller(&self, controller: *mut c_void) -> *const c_void;
}

#[com_interface("CD9A5913-C9EB-46D7-96CA-53ADD1DB89F5")]
pub trait IPlugInEntryPoint2: IUnknown {
    unsafe fn bind_to_document_controller_with_roles(&self, controller: *mut c_void, known: i32, assigned: i32) -> *const c_void;
}

/// Playback renderer, editor renderer, editor view: one instance is all three.
const ROLES: i32 = 7;
/// ARA 2.0, final: the oldest generation with partial archives, which this document needs.
const GENERATION: i32 = 4;

/// ARA packs its structures to the byte on x86, and by their members' sizes on ARM.
macro_rules! ara_structs {
    ($($(#[$m:meta])* struct $n:ident { $($f:ident: $t:ty,)* })*) => {$(
        $(#[$m])*
        #[cfg_attr(any(target_arch = "x86", target_arch = "x86_64"), repr(C, packed))]
        #[cfg_attr(not(any(target_arch = "x86", target_arch = "x86_64")), repr(C))]
        #[derive(Clone, Copy)]
        struct $n { $($f: $t,)* }
        // SAFETY: tables of functions and values handed to the plug-in, never written after they are made.
        unsafe impl Sync for $n {}
    )*};
}

type Unused = usize;

ara_structs! {
    struct Factory {
        size: usize,
        lowest: i32,
        highest: i32,
        id: *const c_char,
        initialize: unsafe extern "C" fn(*const Configuration),
        uninitialize: unsafe extern "C" fn(),
        name: *const c_char,
        maker: *const c_char,
        url: *const c_char,
        version: *const c_char,
        create: unsafe extern "C" fn(*const HostInstance, *const DocumentProperties) -> *const ControllerInstance,
        archive_id: *const c_char,
    }
    struct Configuration {
        size: usize,
        generation: i32,
        assert: *const AssertFn,
    }
    struct HostInstance {
        size: usize,
        audio: Ref,
        audio_calls: *const AudioAccess,
        archive: Ref,
        archive_calls: *const Archiving,
        content: Ref,
        content_calls: *const ContentAccess,
        model: Ref,
        model_calls: *const ModelUpdate,
        playback: Ref,
        playback_calls: *const Playback,
    }
    struct ControllerInstance {
        size: usize,
        controller: Ref,
        calls: *const Controller,
    }
    struct DocumentProperties {
        size: usize,
        name: *const c_char,
    }
    struct ContextProperties {
        size: usize,
        name: *const c_char,
        order: i32,
        color: *const c_void,
    }
    struct SequenceProperties {
        size: usize,
        name: *const c_char,
        order: i32,
        context: Ref,
        color: *const c_void,
    }
    struct SourceProperties {
        size: usize,
        name: *const c_char,
        id: *const c_char,
        samples: i64,
        rate: f64,
        channels: i32,
        merits_64_bit: i32,
    }
    struct ModificationProperties {
        size: usize,
        name: *const c_char,
        id: *const c_char,
    }
    struct RegionProperties {
        size: usize,
        transformation: i32,
        from: f64,
        from_len: f64,
        start: f64,
        len: f64,
        context: Ref,
        sequence: Ref,
        name: *const c_char,
        color: *const c_void,
    }
    struct RestoreFilter {
        size: usize,
        document: i32,
        sources: usize,
        source_archive_ids: *const *const c_char,
        source_ids: *const *const c_char,
        modifications: usize,
        modification_archive_ids: *const *const c_char,
        modification_ids: *const *const c_char,
    }
    struct Selection {
        size: usize,
        regions: usize,
        region_refs: *const Ref,
        sequences: usize,
        sequence_refs: *const Ref,
        range: *const c_void,
    }
    /// `ARADocumentControllerInterface`; what this host does not call is `Unused`.
    struct Controller {
        size: usize,
        destroy: unsafe extern "C" fn(Ref),
        get_factory: Unused,
        begin_editing: unsafe extern "C" fn(Ref),
        end_editing: unsafe extern "C" fn(Ref),
        notify_model_updates: unsafe extern "C" fn(Ref),
        old_archiving: [Unused; 3],
        update_document: Unused,
        create_context: unsafe extern "C" fn(Ref, Ref, *const ContextProperties) -> Ref,
        update_context: Unused,
        update_context_content: unsafe extern "C" fn(Ref, Ref, *const c_void, i32),
        destroy_context: unsafe extern "C" fn(Ref, Ref),
        create_source: unsafe extern "C" fn(Ref, Ref, *const SourceProperties) -> Ref,
        update_source: Unused,
        update_source_content: Unused,
        enable_source: unsafe extern "C" fn(Ref, Ref, i32),
        source_undo: Unused,
        destroy_source: unsafe extern "C" fn(Ref, Ref),
        create_modification: unsafe extern "C" fn(Ref, Ref, Ref, *const ModificationProperties) -> Ref,
        clone_modification: Unused,
        update_modification: Unused,
        modification_undo: Unused,
        destroy_modification: unsafe extern "C" fn(Ref, Ref),
        create_region: unsafe extern "C" fn(Ref, Ref, Ref, *const RegionProperties) -> Ref,
        update_region: unsafe extern "C" fn(Ref, Ref, *const RegionProperties),
        destroy_region: unsafe extern "C" fn(Ref, Ref),
        content: [Unused; 14],
        create_sequence: unsafe extern "C" fn(Ref, Ref, *const SequenceProperties) -> Ref,
        update_sequence: unsafe extern "C" fn(Ref, Ref, *const SequenceProperties),
        destroy_sequence: unsafe extern "C" fn(Ref, Ref),
        head_and_tail: Unused,
        restore: unsafe extern "C" fn(Ref, Ref, *const RestoreFilter) -> i32,
        store: unsafe extern "C" fn(Ref, Ref, *const c_void) -> i32,
    }
    /// `ARAPlugInExtensionInstance`.
    struct Extension {
        size: usize,
        old: [Unused; 2],
        renderer: Ref,
        renderer_calls: *const Renderer,
        editor_renderer: Ref,
        editor_renderer_calls: *const EditorRenderer,
        view: Ref,
        view_calls: *const View,
    }
    struct Renderer {
        size: usize,
        add: unsafe extern "C" fn(Ref, Ref),
        remove: unsafe extern "C" fn(Ref, Ref),
    }
    struct EditorRenderer {
        size: usize,
        add: Unused,
        remove: Unused,
        add_sequence: unsafe extern "C" fn(Ref, Ref),
        remove_sequence: unsafe extern "C" fn(Ref, Ref),
    }
    struct View {
        size: usize,
        select: unsafe extern "C" fn(Ref, *const Selection),
        hide: Unused,
    }
    struct AudioAccess {
        size: usize,
        create: unsafe extern "C" fn(Ref, *const Source, i32) -> *mut Reader,
        read: unsafe extern "C" fn(Ref, *const Reader, i64, i64, *const *mut c_void) -> i32,
        destroy: unsafe extern "C" fn(Ref, *mut Reader),
    }
    struct Archiving {
        size: usize,
        len: unsafe extern "C" fn(Ref, *const Archive) -> usize,
        read: unsafe extern "C" fn(Ref, *const Archive, usize, usize, *mut u8) -> i32,
        write: unsafe extern "C" fn(Ref, *const Mutex<Vec<u8>>, usize, usize, *const u8) -> i32,
        stored: unsafe extern "C" fn(Ref, f32),
        restored: unsafe extern "C" fn(Ref, f32),
        kind: unsafe extern "C" fn(Ref, *const Archive) -> *const c_char,
    }
    struct ContentAccess {
        size: usize,
        context_has: unsafe extern "C" fn(Ref, Ref, i32) -> i32,
        context_grade: unsafe extern "C" fn(Ref, Ref, i32) -> i32,
        context_reader: unsafe extern "C" fn(*const Host, Ref, i32, *const c_void) -> *mut Content,
        source_has: unsafe extern "C" fn(Ref, Ref, i32) -> i32,
        source_grade: unsafe extern "C" fn(Ref, Ref, i32) -> i32,
        source_reader: unsafe extern "C" fn(Ref, Ref, i32, *const c_void) -> *mut Content,
        count: unsafe extern "C" fn(Ref, *const Content) -> i32,
        event: unsafe extern "C" fn(Ref, *const Content, i32) -> *const c_void,
        destroy: unsafe extern "C" fn(Ref, *mut Content),
    }
    struct ModelUpdate {
        size: usize,
        analysis: unsafe extern "C" fn(*const Host, Ref, i32, f32),
        source: unsafe extern "C" fn(*const Host, Ref, *const c_void, i32),
        modification: unsafe extern "C" fn(*const Host, Ref, *const c_void, i32),
        region: unsafe extern "C" fn(*const Host, Ref, *const c_void, i32),
        document: unsafe extern "C" fn(*const Host),
    }
    struct Playback {
        size: usize,
        start: unsafe extern "C" fn(*const Host),
        stop: unsafe extern "C" fn(*const Host),
        seek: unsafe extern "C" fn(*const Host, f64),
        set_cycle: unsafe extern "C" fn(*const Host, f64, f64),
        cycle: unsafe extern "C" fn(*const Host, i32),
    }
    struct TempoEntry {
        at: f64,
        quarter: f64,
    }
    struct BarEntry {
        numerator: i32,
        denominator: i32,
        quarter: f64,
    }
}

type AssertFn = unsafe extern "C" fn(i32, *const c_void, *const c_char);

const TEMPO: i32 = 20;
const BARS: i32 = 21;

/// What the plug-in's calls find: the same for a document's whole life.
struct Host {
    /// Quarter notes a minute, time signature.
    time: Mutex<(f64, (i32, i32))>,
    requests: Mutex<Vec<Request>>,
    attention: Arc<os_host::Attention>,
}

struct Reader {
    source: *const Source,
    double: bool,
}

struct Archive {
    kind: CString,
    bytes: Vec<u8>,
}

enum Content {
    Tempo([TempoEntry; 2]),
    Bars([BarEntry; 1]),
}

/// The plug-in's own checks: seen with OS_DEBUG set.
unsafe extern "C" fn assert_failed(category: i32, _: *const c_void, text: *const c_char) {
    if os_host::debug() && !text.is_null() {
        // SAFETY: a string of the plug-in's.
        eprintln!("[ara] {category}: {}", unsafe { CStr::from_ptr(text) }.to_string_lossy());
    }
}
static ASSERT: AssertFn = assert_failed;

// ---- the plug-in's calls (any thread for the audio, the UI thread for the rest) ----------------------------------

unsafe extern "C" fn reader_new(_: Ref, source: *const Source, double: i32) -> *mut Reader {
    Box::into_raw(Box::new(Reader { source, double: double != 0 }))
}

unsafe extern "C" fn reader_read(_: Ref, reader: *const Reader, at: i64, n: i64, out: *const *mut c_void) -> i32 {
    // SAFETY: a reader made above, whose source lives until it is gone; one buffer of `n` samples a channel.
    unsafe {
        let r = &*reader;
        let s = &*r.source;
        for (c, side) in [&s.audio.left, &s.audio.right].into_iter().take(if s.mono { 1 } else { 2 }).enumerate() {
            let buf = *out.add(c);
            for i in 0..n.max(0) {
                let v = usize::try_from(at + i).ok().and_then(|k| side.get(k)).copied().unwrap_or(0.0);
                if r.double {
                    buf.cast::<f64>().add(i as usize).write_unaligned(f64::from(v));
                } else {
                    buf.cast::<f32>().add(i as usize).write_unaligned(v);
                }
            }
        }
    }
    1
}

unsafe extern "C" fn reader_drop(_: Ref, reader: *mut Reader) {
    // SAFETY: made by `reader_new`, given back once.
    drop(unsafe { Box::from_raw(reader) });
}

unsafe extern "C" fn archive_len(_: Ref, a: *const Archive) -> usize {
    // SAFETY: the archive a restore passes.
    unsafe { (*a).bytes.len() }
}

unsafe extern "C" fn archive_read(_: Ref, a: *const Archive, at: usize, n: usize, out: *mut u8) -> i32 {
    // SAFETY: as above; `out` holds `n` bytes.
    unsafe {
        let Some(part) = at.checked_add(n).and_then(|end| (&(*a).bytes).get(at..end)) else { return 0 };
        std::ptr::copy_nonoverlapping(part.as_ptr(), out, n);
    }
    1
}

unsafe extern "C" fn archive_write(_: Ref, a: *const Mutex<Vec<u8>>, at: usize, n: usize, from: *const u8) -> i32 {
    // SAFETY: the archive a store passes; `from` holds `n` bytes.
    let (Ok(mut b), part) = (unsafe { &*a }.lock(), if n == 0 { &[] } else { unsafe { std::slice::from_raw_parts(from, n) } }) else { return 0 };
    let Some(end) = at.checked_add(n) else { return 0 };
    if b.len() < end {
        b.resize(end, 0);
    }
    b[at..end].copy_from_slice(part);
    1
}

unsafe extern "C" fn progress(_: Ref, _: f32) {}

unsafe extern "C" fn archive_kind(_: Ref, a: *const Archive) -> *const c_char {
    // SAFETY: the archive a restore passes.
    unsafe { (*a).kind.as_ptr() }
}

unsafe extern "C" fn context_has(_: Ref, _: Ref, kind: i32) -> i32 {
    i32::from(kind == TEMPO || kind == BARS)
}

/// The project's own values: what the user set.
unsafe extern "C" fn context_grade(_: Ref, _: Ref, _: i32) -> i32 {
    2
}

unsafe extern "C" fn context_reader(h: *const Host, _: Ref, kind: i32, _: *const c_void) -> *mut Content {
    // SAFETY: the document's host.
    let (tempo, (numerator, denominator)) = unsafe { &*h }.time.lock().map_or((120.0, (4, 4)), |t| *t);
    Box::into_raw(Box::new(match kind {
        BARS => Content::Bars([BarEntry { numerator, denominator, quarter: 0.0 }]),
        _ => Content::Tempo([TempoEntry { at: 0.0, quarter: 0.0 }, TempoEntry { at: 60.0, quarter: tempo }]),
    }))
}

unsafe extern "C" fn source_has(_: Ref, _: Ref, _: i32) -> i32 {
    0
}

unsafe extern "C" fn source_reader(_: Ref, _: Ref, _: i32, _: *const c_void) -> *mut Content {
    std::ptr::null_mut()
}

unsafe extern "C" fn content_count(_: Ref, c: *const Content) -> i32 {
    // SAFETY: made by `context_reader`.
    match unsafe { &*c } {
        Content::Tempo(t) => t.len() as i32,
        Content::Bars(b) => b.len() as i32,
    }
}

unsafe extern "C" fn content_event(_: Ref, c: *const Content, i: i32) -> *const c_void {
    let i = i.max(0) as usize;
    // SAFETY: made by `context_reader`; the entry lives as long as it.
    let at = match unsafe { &*c } {
        Content::Tempo(t) => t.get(i).map(|e| std::ptr::from_ref(e).cast()),
        Content::Bars(b) => b.get(i).map(|e| std::ptr::from_ref(e).cast()),
    };
    at.unwrap_or(std::ptr::null())
}

unsafe extern "C" fn content_drop(_: Ref, c: *mut Content) {
    // SAFETY: made by `context_reader`, given back once.
    drop(unsafe { Box::from_raw(c) });
}

/// # Safety
/// `h` is a document's host.
unsafe fn ask(h: *const Host, r: Request) {
    // SAFETY: the caller's.
    let h = unsafe { &*h };
    if let Ok(mut v) = h.requests.lock() {
        if v.last() != Some(&r) {
            v.push(r);
        }
    }
    h.attention.raise();
    os_host::wake();
}

unsafe extern "C" fn analysis(_: *const Host, _: Ref, _: i32, _: f32) {}
unsafe extern "C" fn source_changed(_: *const Host, _: Ref, _: *const c_void, _: i32) {}
unsafe extern "C" fn edited(h: *const Host, _: Ref, _: *const c_void, _: i32) {
    // SAFETY: the document's host (here and below).
    unsafe { ask(h, Request::Edited) }
}
unsafe extern "C" fn region_changed(_: *const Host, _: Ref, _: *const c_void, _: i32) {}
unsafe extern "C" fn document_changed(h: *const Host) {
    unsafe { ask(h, Request::Edited) }
}
unsafe extern "C" fn play(h: *const Host) {
    unsafe { ask(h, Request::Play) }
}
unsafe extern "C" fn stop(h: *const Host) {
    unsafe { ask(h, Request::Stop) }
}
unsafe extern "C" fn seek(h: *const Host, at: f64) {
    unsafe { ask(h, Request::Seek(at)) }
}
// The loop is the user's, set in the arranger.
unsafe extern "C" fn set_cycle(_: *const Host, _: f64, _: f64) {}
unsafe extern "C" fn cycle(_: *const Host, _: i32) {}

static AUDIO: AudioAccess = AudioAccess { size: size_of::<AudioAccess>(), create: reader_new, read: reader_read, destroy: reader_drop };
static ARCHIVING: Archiving = Archiving { size: size_of::<Archiving>(), len: archive_len, read: archive_read, write: archive_write, stored: progress, restored: progress, kind: archive_kind };
static CONTENT: ContentAccess = ContentAccess {
    size: size_of::<ContentAccess>(),
    context_has,
    context_grade,
    context_reader,
    source_has,
    source_grade: context_grade,
    source_reader,
    count: content_count,
    event: content_event,
    destroy: content_drop,
};
static MODEL: ModelUpdate = ModelUpdate { size: size_of::<ModelUpdate>(), analysis, source: source_changed, modification: edited, region: region_changed, document: document_changed };
static PLAYBACK: Playback = Playback { size: size_of::<Playback>(), start: play, stop, seek, set_cycle, cycle };

// ---- the document ------------------------------------------------------------------------------------------------

/// A file of the document and its edits.
struct Held {
    source: Arc<Source>,
    source_ref: Ref,
    edits_ref: Ref,
    /// The plug-in may read it: a clip plays it.
    open: bool,
}

/// The document of one instance.
pub struct Document {
    controller: Ref,
    calls: *const Controller,
    extension: *const Extension,
    host: Box<Host>,
    context: Ref,
    sequence: Ref,
    held: Vec<Held>,
    /// The regions of `doc`, in its order.
    regions: Vec<Ref>,
    pub doc: Doc,
    /// The edits it was loaded with, for the files that come.
    loaded: Vec<Arc<Archive>>,
    /// The edits of the files that went, by source.
    gone: HashMap<String, Arc<Archive>>,
    kind: CString,
}

fn text(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}

/// Calls entry `$f` of a table of the plug-in's.
macro_rules! call {
    ($t:expr, $f:ident($($a:expr),*)) => {{
        let f = (*$t).$f;
        f($($a),*)
    }};
}

impl Document {
    /// A document of the plug-in whose component is `entry`, and the instance bound to it: before anything else is asked
    /// of the instance.
    ///
    /// # Safety
    /// `entry` / `entry2` are the interfaces of one live component, not active, without state or editor; `started` is its
    /// module's.
    pub unsafe fn bind(entry: &vst3_sys::VstPtr<dyn IPlugInEntryPoint>, entry2: &vst3_sys::VstPtr<dyn IPlugInEntryPoint2>, started: &OnceLock<Started>, attention: Arc<os_host::Attention>) -> Result<Document, String> {
        // SAFETY: the plug-in's factory lives as long as its module, which the instance keeps; the calls follow the order
        // the API asks for.
        unsafe {
            let factory = entry.get_factory().cast::<Factory>();
            if factory.is_null() {
                return Err("it has no ARA factory".into());
            }
            let f = *factory;
            if f.highest < GENERATION || f.lowest > GENERATION {
                return Err("it works through another version of ARA".into());
            }
            started.get_or_init(|| Started::new(factory));
            let host = Box::new(Host { time: Mutex::new((120.0, (4, 4))), requests: Mutex::default(), attention });
            let h = std::ptr::from_ref::<Host>(&host).cast_mut().cast::<c_void>();
            let instance = HostInstance {
                size: size_of::<HostInstance>(),
                audio: h,
                audio_calls: &raw const AUDIO,
                archive: h,
                archive_calls: &raw const ARCHIVING,
                content: h,
                content_calls: &raw const CONTENT,
                model: h,
                model_calls: &raw const MODEL,
                playback: h,
                playback_calls: &raw const PLAYBACK,
            };
            // Kept by the plug-in as long as the document: 80 bytes for each instance.
            let instance: &'static HostInstance = Box::leak(Box::new(instance));
            let name = text("ONIRIQUE Studio");
            let made = (f.create)(instance, &DocumentProperties { size: size_of::<DocumentProperties>(), name: name.as_ptr() });
            if made.is_null() {
                return Err("it could not start a document".into());
            }
            let (controller, calls) = ((*made).controller, (*made).calls);
            if (*calls).size < size_of::<Controller>() {
                call!(calls, destroy(controller));
                return Err("it works through another version of ARA".into());
            }
            call!(calls, begin_editing(controller));
            let context = call!(calls, create_context(controller, h, &ContextProperties { size: size_of::<ContextProperties>(), name: name.as_ptr(), order: 0, color: std::ptr::null() }));
            let sequence = call!(calls, create_sequence(controller, h, &SequenceProperties { size: size_of::<SequenceProperties>(), name: name.as_ptr(), order: 0, context, color: std::ptr::null() }));
            call!(calls, end_editing(controller));
            let extension = entry2.bind_to_document_controller_with_roles(controller, ROLES, ROLES).cast::<Extension>();
            let kind = CStr::from_ptr(f.archive_id).to_owned();
            let d = Document { controller, calls, extension, host, context, sequence, held: Vec::new(), regions: Vec::new(), doc: Doc::default(), loaded: Vec::new(), gone: HashMap::new(), kind };
            if extension.is_null() {
                return Err("it refused to work through ARA".into());
            }
            let e = *extension;
            if !e.editor_renderer.is_null() && !e.editor_renderer_calls.is_null() {
                call!(e.editor_renderer_calls, add_sequence(e.editor_renderer, sequence));
            }
            Ok(d)
        }
    }

    /// Whether the regions the instance plays change with `doc`: it may not be processing then.
    pub fn plays_others(&self, doc: &Doc) -> bool {
        let keys = |d: &Doc| d.regions.iter().map(|r| (r.key, r.source.id.clone())).collect::<Vec<_>>();
        keys(&self.doc) != keys(doc)
    }

    /// The document becomes `doc`; edits of files that are back, or were saved with the project, come with them.
    pub fn sync(&mut self, doc: &Doc) {
        if *doc == self.doc {
            return;
        }
        let gone: Vec<usize> = (0..self.held.len()).filter(|&i| !doc.sources.contains(&self.held[i].source)).collect();
        if let Some(bytes) = self.store().filter(|_| !gone.is_empty()) {
            let a = Arc::new(Archive { kind: self.kind.clone(), bytes });
            self.gone.extend(gone.iter().map(|&i| (self.held[i].source.id.clone(), a.clone())));
        }
        let (c, t) = (self.controller, self.calls);
        // SAFETY: the document's own objects, on the UI thread; what is passed lives through each call.
        unsafe {
            let ext = *self.extension;
            call!(t, begin_editing(c));
            if (doc.tempo, doc.signature) != (self.doc.tempo, self.doc.signature) {
                if let Ok(mut h) = self.host.time.lock() {
                    *h = (doc.tempo, doc.signature);
                }
                call!(t, update_context_content(c, self.context, std::ptr::null(), 0));
            }
            if doc.name != self.doc.name {
                let name = text(&doc.name);
                call!(t, update_sequence(c, self.sequence, &SequenceProperties { size: size_of::<SequenceProperties>(), name: name.as_ptr(), order: 0, context: self.context, color: std::ptr::null() }));
            }
            // The regions that stay keep their object; the others go before the files they play.
            let mut old: Vec<(Region, Ref)> = self.doc.regions.drain(..).zip(self.regions.drain(..)).collect();
            let kept: Vec<Option<(Region, Ref)>> = doc.regions.iter().map(|r| old.iter().position(|o| o.0.key == r.key && o.0.source == r.source).map(|i| old.swap_remove(i))).collect();
            for (_, r) in old {
                call!(ext.renderer_calls, remove(ext.renderer, r));
                call!(t, destroy_region(c, r));
            }
            for i in gone.into_iter().rev() {
                self.release(i);
            }
            let first_new = self.held.len();
            for s in &doc.sources {
                if !self.held.iter().any(|h| h.source == *s) {
                    self.hold(s);
                }
            }
            self.bring_back(first_new);
            for (r, kept) in doc.regions.iter().zip(kept) {
                let name = text(&r.source.name);
                let p = RegionProperties {
                    size: size_of::<RegionProperties>(),
                    transformation: 0,
                    from: r.from,
                    from_len: r.len,
                    start: r.start,
                    len: r.len,
                    context: self.context,
                    sequence: self.sequence,
                    name: name.as_ptr(),
                    color: std::ptr::null(),
                };
                let made = match kept {
                    Some((was, at)) => {
                        if (was.start, was.len, was.from) != (r.start, r.len, r.from) {
                            call!(t, update_region(c, at, &p));
                        }
                        at
                    }
                    None => {
                        let edits = self.held.iter().find(|h| h.source == r.source).map_or(std::ptr::null_mut(), |h| h.edits_ref);
                        let at = call!(t, create_region(c, edits, r.key as usize as Ref, &p));
                        call!(ext.renderer_calls, add(ext.renderer, at));
                        at
                    }
                };
                self.regions.push(made);
            }
            call!(t, end_editing(c));
            for h in &mut self.held {
                let open = doc.regions.iter().any(|r| r.source == h.source);
                if open != std::mem::replace(&mut h.open, open) {
                    call!(t, enable_source(c, h.source_ref, i32::from(open)));
                }
            }
        }
        self.doc = doc.clone();
    }

    /// # Safety
    /// Between `begin_editing` and `end_editing`.
    unsafe fn hold(&mut self, s: &Arc<Source>) {
        let (name, id) = (text(&s.name), text(&s.id));
        // SAFETY: the document's own objects; the source is held as long as the plug-in knows it.
        unsafe {
            let p = SourceProperties {
                size: size_of::<SourceProperties>(),
                name: name.as_ptr(),
                id: id.as_ptr(),
                samples: s.audio.frames() as i64,
                rate: f64::from(s.audio.rate),
                channels: if s.mono { 1 } else { 2 },
                merits_64_bit: 0,
            };
            let source_ref = call!(self.calls, create_source(self.controller, Arc::as_ptr(s).cast_mut().cast(), &p));
            let m = ModificationProperties { size: size_of::<ModificationProperties>(), name: name.as_ptr(), id: id.as_ptr() };
            let edits_ref = call!(self.calls, create_modification(self.controller, source_ref, Arc::as_ptr(s).cast_mut().cast(), &m));
            self.held.push(Held { source: s.clone(), source_ref, edits_ref, open: false });
        }
    }

    /// # Safety
    /// As [`Self::hold`], and no region plays it any more.
    unsafe fn release(&mut self, i: usize) {
        let h = self.held.remove(i);
        // SAFETY: the document's own objects, in the order they depend on each other.
        unsafe {
            if h.open {
                call!(self.calls, enable_source(self.controller, h.source_ref, 0));
            }
            call!(self.calls, destroy_modification(self.controller, h.edits_ref));
            call!(self.calls, destroy_source(self.controller, h.source_ref));
        }
    }

    /// The saved edits of the files held from `first` on.
    ///
    /// # Safety
    /// As [`Self::hold`].
    unsafe fn bring_back(&self, first: usize) {
        let (went, new): (Vec<&Held>, Vec<&Held>) = self.held[first..].iter().partition(|h| self.gone.contains_key(&h.source.id));
        let mut parts: Vec<(&Archive, Vec<&Held>)> = went.into_iter().map(|h| (&*self.gone[&h.source.id], vec![h])).collect();
        if !new.is_empty() {
            parts.extend(self.loaded.iter().map(|a| (&**a, new.clone())));
        }
        for (a, held) in parts {
            let ids: Vec<CString> = held.iter().map(|h| text(&h.source.id)).collect();
            let ids: Vec<*const c_char> = ids.iter().map(|i| i.as_ptr()).collect();
            let f = RestoreFilter {
                size: size_of::<RestoreFilter>(),
                document: i32::from(first == 0),
                sources: ids.len(),
                source_archive_ids: ids.as_ptr(),
                source_ids: ids.as_ptr(),
                modifications: ids.len(),
                modification_archive_ids: ids.as_ptr(),
                modification_ids: ids.as_ptr(),
            };
            // SAFETY: the archive and the filter live through the call.
            let ok = unsafe { call!(self.calls, restore(self.controller, std::ptr::from_ref::<Archive>(a).cast_mut().cast(), &f)) };
            if ok == 0 && os_host::debug() {
                eprintln!("[ara] some edits could not be read back");
            }
        }
    }

    fn store(&self) -> Option<Vec<u8>> {
        if self.held.is_empty() {
            return None;
        }
        let out = Mutex::new(Vec::new());
        // SAFETY: outside an edit, on the UI thread; the archive lives through the call.
        let ok = unsafe { call!(self.calls, store(self.controller, (&raw const out).cast_mut().cast(), std::ptr::null())) };
        out.into_inner().ok().filter(|_| ok != 0)
    }

    /// The edits, for the project's file: with `plugin`, the instance's own state. Those it was loaded with stay while
    /// files are missing.
    pub fn save(&self, plugin: Vec<u8>) -> State {
        let mut archives = Vec::new();
        if self.held.is_empty() || self.doc.missing {
            archives.extend(self.loaded.iter().map(|a| Saved { kind: a.kind.to_string_lossy().into_owned(), bytes: a.bytes.clone() }));
        }
        archives.extend(self.store().map(|bytes| Saved { kind: self.kind.to_string_lossy().into_owned(), bytes }));
        State { archives, plugin }
    }

    /// The edits `archives`: the files the document has take them at once, those to come as they do.
    pub fn load(&mut self, archives: Vec<Saved>) {
        self.loaded = archives.into_iter().map(|a| Arc::new(Archive { kind: text(&a.kind), bytes: a.bytes })).collect();
        self.gone.clear();
        if self.held.is_empty() || self.loaded.is_empty() {
            return;
        }
        // SAFETY: an edit of its own on the UI thread.
        unsafe {
            call!(self.calls, begin_editing(self.controller));
            self.bring_back(0);
            call!(self.calls, end_editing(self.controller));
        }
    }

    /// Shows region `key` in the plug-in's editor.
    pub fn select(&self, key: u64) {
        let Some(i) = self.doc.regions.iter().position(|r| r.key == key) else { return };
        // SAFETY: the document's own objects; the selection lives through the call.
        unsafe {
            let ext = *self.extension;
            if ext.view.is_null() || ext.view_calls.is_null() {
                return;
            }
            let s = Selection { size: size_of::<Selection>(), regions: 1, region_refs: &self.regions[i], sequences: 1, sequence_refs: &self.sequence, range: std::ptr::null() };
            call!(ext.view_calls, select(ext.view, &s));
        }
    }

    /// Lets the plug-in tell what it changed; every tick.
    pub fn idle(&self) {
        // SAFETY: outside an edit, on the UI thread.
        unsafe { call!(self.calls, notify_model_updates(self.controller)) };
    }

    pub fn take_requests(&self) -> Vec<Request> {
        self.host.requests.lock().map(|mut r| std::mem::take(&mut *r)).unwrap_or_default()
    }
}

impl Drop for Document {
    /// With the instance still there but inactive.
    fn drop(&mut self) {
        let (c, t) = (self.controller, self.calls);
        // SAFETY: the document's own objects, each before what it depends on; nothing uses them any more.
        unsafe {
            call!(t, begin_editing(c));
            if !self.extension.is_null() {
                let ext = *self.extension;
                for &r in &self.regions {
                    call!(ext.renderer_calls, remove(ext.renderer, r));
                }
                if !ext.editor_renderer.is_null() && !ext.editor_renderer_calls.is_null() {
                    call!(ext.editor_renderer_calls, remove_sequence(ext.editor_renderer, self.sequence));
                }
            }
            for &r in &self.regions {
                call!(t, destroy_region(c, r));
            }
            for i in (0..self.held.len()).rev() {
                self.release(i);
            }
            call!(t, destroy_sequence(c, self.sequence));
            call!(t, destroy_context(c, self.context));
            call!(t, end_editing(c));
            call!(t, destroy(c));
        }
    }
}

/// ARA started in a plug-in's module, by its factory; ended with the last of the [`crate::Module`]s of that file.
pub struct Started(usize);

/// How many hold each factory's.
static STARTED: Mutex<Vec<usize>> = Mutex::new(Vec::new());

impl Started {
    /// # Safety
    /// `factory` is the live factory of a module that stays loaded as long as this.
    unsafe fn new(factory: *const Factory) -> Started {
        let mut held = STARTED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if !held.contains(&(factory as usize)) {
            // SAFETY: the caller's; before any other call of the factory's.
            unsafe { ((*factory).initialize)(&Configuration { size: size_of::<Configuration>(), generation: GENERATION, assert: &raw const ASSERT }) };
        }
        held.push(factory as usize);
        Started(factory as usize)
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        let mut held = STARTED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(i) = held.iter().position(|&f| f == self.0) {
            held.swap_remove(i);
        }
        if !held.contains(&self.0) {
            // SAFETY: the module is still loaded and its last document is gone.
            unsafe { ((*(self.0 as *const Factory)).uninitialize)() };
        }
    }
}
