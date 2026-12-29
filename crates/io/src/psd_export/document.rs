use super::PSD_MAX_FILE_SIZE;
use super::estimate::{MERGED_RENDERED, MERGED_WEIGHT, fit_psd_size, psd_version, sign_global_blocks};
use super::merged::{cmyk_of, merged_planes, placeholder_planes};
use super::resources::{global_block, guides_resource, keep_imported_resource, legacy_name, pascal_names_resource, path_resources, unicode_names_resource};
use super::smart::{SmartOut, link_group_resource};
use super::{
    ColorMode, Compression, Document, Ex, GlobalLayerMask, Header, ImageData, ImageResource, Interrupt, LayerContent, LayerInfo, LayerInfoPlacement,
    MaskParameters, PixelFormat, PsdExportOptions, PsdFile, PsdMode, ResolutionInfo, SampleType, TaggedBlock, deinterleave, ids, psd_background, psd_depth,
    psd_mode, q255, version_info_resource,
};

/// Converts a document to a PSD file model (see [`document_to_psd_with`]).
/// Pattern export failures return an error because this API cannot report omissions as warnings.
/// Other representation warnings retain the convenience API's existing policy of being omitted.
pub fn document_to_psd(doc: &Document) -> Result<PsdFile, crate::IoError> {
    document_to_psd_with_pattern_limit(doc, photocraft_doc::pattern::MAX_WORKING_BYTES)
}

fn document_to_psd_with_pattern_limit(doc: &Document, limit: u64) -> Result<PsdFile, crate::IoError> {
    let patterns = crate::pattern_map::export_global_blocks_with_limit(doc, limit).map_err(crate::IoError::Unsupported)?;
    Ok(document_to_psd_sized_with_patterns(doc, &PsdExportOptions::default(), 0, &Interrupt::NONE, PSD_MAX_FILE_SIZE, Some(&patterns)).0)
}

/// Converts a document to a PSD/PSB file model, returning warnings about
/// anything that could not be represented. The merged composite is rendered
/// with `photocraft_compose::flatten`.
pub fn document_to_psd_with(doc: &Document, opts: &PsdExportOptions) -> (PsdFile, Vec<String>) {
    document_to_psd_sized(doc, opts, 0, &Interrupt::NONE, PSD_MAX_FILE_SIZE)
}

/// [`document_to_psd_with`] for a background save (#3389): reports progress through `ctl` after
/// each layer record and each band of the merged composite. Once `ctl` is cancelled it stops
/// early and returns an **incomplete** model: callers check `ctl` and discard it.
pub(crate) fn document_to_psd_interruptible(doc: &Document, opts: &PsdExportOptions, ctl: &Interrupt) -> (PsdFile, Vec<String>) {
    document_to_psd_sized(doc, opts, 0, ctl, PSD_MAX_FILE_SIZE)
}

/// [`document_to_psd_with`] for a document embedded `depth` smart objects deep.
pub(super) fn document_to_psd_nested(doc: &Document, opts: &PsdExportOptions, depth: u32, ctl: &Interrupt) -> (PsdFile, Vec<String>) {
    document_to_psd_sized(doc, opts, depth, ctl, PSD_MAX_FILE_SIZE)
}

/// Export with a caller-selected PSD size limit; the test suite lowers it to exercise promotion.
pub(super) fn document_to_psd_sized(doc: &Document, opts: &PsdExportOptions, depth: u32, ctl: &Interrupt, size_limit: u64) -> (PsdFile, Vec<String>) {
    document_to_psd_sized_with_patterns(doc, opts, depth, ctl, size_limit, None)
}

fn document_to_psd_sized_with_patterns(
    doc: &Document,
    opts: &PsdExportOptions,
    depth: u32,
    ctl: &Interrupt,
    size_limit: u64,
    patterns: Option<&[photocraft_doc::PsdGlobalBlock]>,
) -> (PsdFile, Vec<String>) {
    // fork(live-effects, smart-objects-io): layers with live filters are written as they look (UPSTREAM.md › Live Effects).
    let mut notes = Vec::new();
    let baked = bake_live_filters(doc, &mut notes);
    let (file, mut warnings) = baked_document_to_psd(baked.as_ref().unwrap_or(doc), opts, depth, ctl, size_limit, patterns);
    warnings.append(&mut notes);
    (file, warnings)
}

fn baked_document_to_psd(
    doc: &Document,
    opts: &PsdExportOptions,
    depth: u32,
    ctl: &Interrupt,
    size_limit: u64,
    patterns: Option<&[photocraft_doc::PsdGlobalBlock]>,
) -> (PsdFile, Vec<String>) {
    let layerless_limit = opts.size_limit_psb.then_some(size_limit);
    if doc.mode == ColorMode::Multichannel {
        return crate::multichannel_map::document_to_psd(doc, opts.force_psb, layerless_limit, patterns);
    }
    if let Some(file) = crate::palette_map::document_to_psd(doc, opts.force_psb, layerless_limit, patterns) {
        return file;
    }
    let fmt = doc.pixel_format();
    export_supported_document(doc, opts, depth, ctl, fmt, size_limit, patterns)
}

fn export_supported_document(
    doc: &Document,
    opts: &PsdExportOptions,
    depth: u32,
    ctl: &Interrupt,
    fmt: PixelFormat,
    size_limit: u64,
    patterns: Option<&[photocraft_doc::PsdGlobalBlock]>,
) -> (PsdFile, Vec<String>) {
    // A Duotone is written over its grey plate with its inks: the block it was imported with,
    // verbatim, while the inks are unedited, else one made from them (`duotone_map`). Photoshop
    // has only 8-bit Duotone: it refuses to open a 16-bit one.
    let duotone_inks: Option<Vec<u8>> = doc
        .duotone
        .as_ref()
        .filter(|d| !d.inks.is_empty() && doc.mode == ColorMode::Duotone && fmt.mode == ColorMode::Grayscale && fmt.sample == SampleType::U8)
        .map(|d| d.psd_raw.as_deref().map_or_else(|| crate::duotone_map::write(d), <[u8]>::to_vec));
    let sample = fmt.sample;
    let cc = fmt.mode.color_channels();
    let big = doc.size.width > 30_000 || doc.size.height > 30_000;
    let version = psd_version(doc, opts.force_psb);
    let mut ex = Ex {
        ctl: *ctl,
        fmt,
        dpi: doc.resolution_dpi,
        document: opts.document_path.clone(),
        read_linked_files: opts.read_linked_files,
        text_styles: doc.text_styles.clone(),
        text_index: Default::default(),
        mask_fmt: PixelFormat::new(ColorMode::Grayscale, sample, false),
        cc,
        cmyk: fmt.mode == ColorMode::Cmyk,
        version,
        next_id: 0,
        used_ids: Default::default(),
        layer_ids: Default::default(),
        canvas: doc.bounds(),
        records: Vec::new(),
        warnings: Vec::new(),
        guides: doc.guides.clone(),
        comps: (!crate::comps_map::comps_unchanged(doc)).then(|| (doc.layer_comps.clone(), doc.last_document_state.clone())),
        smart: SmartOut::new(doc, depth),
        patterns: doc.patterns.clone(),
        background: psd_background(doc),
        stage: {
            let raw = doc.size.area().saturating_mul(fmt.bytes_per_pixel() as u64).saturating_mul(doc.walk().len() as u64 + 1);
            super::stage::Stage::for_document(raw, opts.stage_on_scratch_from)
        },
    };
    add_format_warnings(doc, opts, fmt, big, duotone_inks.is_some(), &mut ex.warnings);
    index_layer_ids_and_text(doc, &mut ex);
    // Progress: one unit per layer record, then the merged composite (#3389).
    let records = doc.walk().len() as f32;
    let units = records + MERGED_WEIGHT;
    let layers_share = records / units;
    let mut done = 0.0f32;
    let mut tick = || {
        done += 1.0;
        ctl.progress(done / units);
        !ctl.cancelled()
    };
    let space = photocraft_compose::cmyk_space(doc);
    photocraft_color::convert::with_cmyk_space(space.as_ref(), || ex.emit(&doc.layers, &mut tick));
    ctl.progress(layers_share);

    let merged = prepare_merged_planes(doc, &mut ex, opts, ctl, fmt, duotone_inks.is_some(), layers_share);
    let MergedExport { header, image_data, extra, has_alpha, quick_mask_id, real_merged } = merged;

    // Resources.
    let mut resources = vec![
        // hRes/vRes are always pixels per inch. The display unit written here is inches.
        ImageResource::new(ids::RESOLUTION_INFO, ResolutionInfo::from_dpi(f64::from(doc.resolution_dpi)).to_bytes()),
        ImageResource::new(ids::GLOBAL_ANGLE, (doc.global_light.angle.round() as i32).to_be_bytes().to_vec()),
        ImageResource::new(ids::GLOBAL_ALTITUDE, (doc.global_light.altitude.round() as i32).to_be_bytes().to_vec()),
    ];
    if let Some(icc) = &doc.icc_profile {
        resources.push(ImageResource::new(ids::ICC_PROFILE, icc.to_vec()));
    }
    if !doc.guides.horizontal.is_empty() || !doc.guides.vertical.is_empty() {
        resources.push(ImageResource::new(1032, guides_resource(doc)));
        resources.extend(crate::guides_map::fresh_resources(doc)); // fork(guides-fields-text)
    }
    if !extra.is_empty() {
        // One entry per extra channel, the merged transparency included (as in every file
        // Photoshop opens; one short, Photoshop refuses the file with "unexpected end-of-file").
        let names: Vec<&str> = has_alpha.then_some("Transparency").into_iter().chain(extra.iter().map(|a| a.name.as_str())).collect();
        resources.push(ImageResource::new(1006, pascal_names_resource(&names)));
        resources.push(ImageResource::new(1045, unicode_names_resource(&names)));
        resources.push(ImageResource::new(crate::channel_map::DISPLAY_INFO, crate::channel_map::display_info(&extra, has_alpha)));
        // Photoshop writes 1053 in every file with an extra channel. Its absence is how a file from
        // an earlier PhotoCraft is told apart (`psd_import::earlier_photocraft_spot_planes`).
        resources.push(ImageResource::new(crate::channel_map::ALPHA_IDENTIFIERS, crate::channel_map::alpha_identifiers(has_alpha, extra.len())));
    }
    if let Some(id) = quick_mask_id {
        let mut data = id.to_be_bytes().to_vec();
        data.push(0);
        resources.push(ImageResource::new(crate::channel_map::QUICK_MASK_INFO, data));
    }
    resources.extend(path_resources(doc, &mut ex.warnings));
    if let Some(groups) = link_group_resource(&doc.layers) {
        resources.push(ImageResource::new(ids::LAYER_GROUP_INFO, groups));
    }
    // The pixels are saved as they are shown: never let a reader rotate them again. The XMP and
    // EXIF resolution follow the ResolutionInfo resource, so no copy contradicts it (#1691).
    let ppi = Some((doc.resolution_dpi, doc.resolution_dpi)).filter(|d| d.0 > 0.0);
    if let Some(x) = &doc.metadata.xmp {
        resources.push(ImageResource::new(ids::XMP, photocraft_codecs::export_xmp(x, ppi).as_bytes().to_vec()));
    }
    if let Some(e) = &doc.metadata.exif {
        resources.push(ImageResource::new(ids::EXIF, photocraft_codecs::export_exif(e, ppi).into_owned()));
    }
    let mut global_blocks = Vec::new();
    // The warning-free entry point has already encoded every pattern successfully.
    // Reuse those blocks rather than allocating and converting the library a second time.
    let patterns = patterns.map_or_else(|| crate::pattern_map::export_global_blocks_with_warnings(doc, &mut ex.warnings), <[_]>::to_vec);
    let preserved = ex.smart.finish(crate::annotations_map::export_blocks(doc, patterns));
    // The type layers' `Txt2` is regenerated (the auto-kern modes live there, and a preserved
    // block goes stale as text is edited): one object per `TextIndex`, at the slot each layer's
    // `TySh` names (unused slots stay empty; see `photocraft_text::psd::build_txt2`). The block
    // it replaces is handed over so a kept object keeps everything the file held beyond its text
    // and style runs (Photoshop's `/21 /1` glyph pen positions, …).
    let text_layers: Vec<(i32, &photocraft_doc::TextLayer)> = doc
        .walk()
        .into_iter()
        .filter_map(|(_, _, l)| match &l.content {
            LayerContent::Text(t) => Some((ex.text_index.get(&l.id).copied().unwrap_or(0), t)),
            _ => None,
        })
        .collect();
    let previous = (!text_layers.is_empty()).then(|| preserved.iter().find(|(_, key, _)| key == b"Txt2").map(|(_, _, data)| data.to_vec())).flatten();
    // A fresh document of ordinary (Metrics) text with no Txt2-only OpenType settings has nothing
    // to put in `Txt2`, and Photoshop never writes its empty `<< /0 << >> >>` stub — readers such
    // as Photopea reject it (#3514). Keep the block when the file had one (round-trip its pen
    // positions/extras), a layer is Optical (#1348), or a layer carries stylistic sets / other
    // Txt2-only features (#10308).
    // A restyle that would lose a style's fill colour is refused: the file's own block stays as it
    // was, and the export says so.
    let txt2 = (previous.is_some() || photocraft_text::psd::needs_txt2(&text_layers)).then(|| {
        photocraft_text::psd::build_txt2_at(&text_layers, previous.as_deref(), ex.dpi).unwrap_or_else(|e| {
            ex.warnings.push(format!("type styles were not updated in the file's text block: {e}"));
            previous.clone().unwrap_or_default()
        })
    });
    for (sig, key, data) in preserved {
        // With no type layers left the opened file's `Txt2` describes text that is gone (fonts and
        // layout caches, often most of the file): Photoshop drops it, and so does the save (#9563).
        if key == *b"Txt2" && (txt2.is_some() || text_layers.is_empty()) {
            continue;
        }
        // A kept layer block (one the import could not read, #2700) describes layers the
        // document doesn't have. The document's own layers are written below, and a file holds
        // one layer list: a second `Lr16`/`Lr32` would contradict it.
        if !ex.records.is_empty() && matches!(&key, b"Lr16" | b"Lr32" | b"Layr") {
            continue;
        }
        let block = global_block(sig, key, &data);
        // A kept merged-transparency marker describes the opened file's composite. Over an opaque
        // one it would make the first alpha channel read back as the transparency, and vanish.
        if !has_alpha && block.is_merged_transparency_marker() {
            continue;
        }
        global_blocks.push(block);
    }
    if let Some(txt2) = txt2 {
        let mut tb = TaggedBlock::new(*b"Txt2", txt2.clone());
        tb.signature = *b"8BIM";
        tb.padding = Some(vec![0; (4 - txt2.len() % 4) % 4]);
        global_blocks.push(tb);
    }
    let comps_resource = ex.comps.is_some().then(|| crate::comps_map::write_comps_resource(doc));
    let (slices_resource, slices_warning) = crate::slices_map::export_resource(doc, &ex.layer_ids);
    if let Some(warning) = slices_warning {
        ex.warnings.push(warning);
    }
    for (id, name, data) in &doc.metadata.psd_resources {
        // Layer comps: the preserved list while unchanged, else regenerated (or dropped) below.
        if *id == crate::comps_map::LAYER_COMPS && comps_resource.is_some() {
            continue;
        }
        // Slices: the preserved resource while unchanged, else regenerated (or dropped) below.
        if *id == crate::slices_map::SLICES && slices_resource.is_some() {
            continue;
        }
        if !keep_imported_resource(doc, *id, data) {
            continue;
        }
        // 1053 is written afresh with the extra channels. A kept copy (from a Multichannel file, or
        // a document saved by an earlier version) would be a second one, or list channels that
        // are gone.
        if *id == crate::channel_map::ALPHA_IDENTIFIERS {
            continue;
        }
        let mut r = ImageResource::new(*id, data.to_vec());
        r.name = legacy_name(name);
        resources.push(r);
    }
    if let Some(data) = crate::annotations_map::fresh_scale_resource(doc) {
        resources.push(ImageResource::new(crate::annotations_map::MEASUREMENT_SCALE, data));
    }
    resources.extend(crate::annotations_map::fresh_count_resource(doc, &mut ex.warnings));
    if let Some(Some(data)) = comps_resource {
        resources.push(ImageResource::new(crate::comps_map::LAYER_COMPS, data));
    }
    if let Some(Some(data)) = slices_resource {
        resources.push(ImageResource::new(crate::slices_map::SLICES, data));
    }
    resources.push(version_info_resource(real_merged));

    let has_layers = !ex.records.is_empty();
    // Photoshop writes a merged-transparency marker (`Mtrn`, `Mt16`, `Mt32`; `MTrn` in a TIFF)
    // before the layer block, and won't open a file whose `Lr32` comes first (#5068): the layer
    // block goes right after the last kept marker, else first.
    let index = global_blocks.iter().rposition(TaggedBlock::is_merged_transparency_marker).map_or(0, |i| i + 1);
    let placement = match (has_layers, sample) {
        (true, SampleType::U16) => LayerInfoPlacement::GlobalBlock { index, signature: *b"8BIM", key: *b"Lr16", padding: None },
        (true, SampleType::F32) => LayerInfoPlacement::GlobalBlock { index, signature: *b"8BIM", key: *b"Lr32", padding: None },
        _ => LayerInfoPlacement::Section,
    };
    let records = std::mem::take(&mut ex.records);
    let mut layer_info = has_layers.then_some(LayerInfo { merged_alpha: has_alpha, layers: records, padding: None });
    if let Some(info) = &mut layer_info {
        // Photoshop pads the layer info to 4 bytes (an even pad misaligns readers after a global
        // `Lr16`/`Lr32` block, #200). A length that cannot be computed keeps the even default.
        // A global block's length is the exact data length and its padding to 4 follows the block:
        // readers that check that length exactly (Unity's PSD Importer) reject it otherwise (#4654).
        if matches!(placement, LayerInfoPlacement::GlobalBlock { .. }) {
            info.padding = Some(Vec::new());
        } else if info.pad_to(version, 4).is_err() {
            info.padding = None;
        }
    }
    // 32-bit files carry Photoshop's HDR toning records as Color Mode Data; Photoshop will not
    // open a 32-bit file without them (#291).
    let color_mode_data = match duotone_inks {
        Some(raw) => raw,
        None => photocraft_psd::hdr::color_mode_data_for_depth(header.depth),
    };
    let mut file = PsdFile {
        header,
        color_mode_data,
        resources,
        layer_info,
        layer_info_placement: placement,
        global_layer_mask: (has_layers || !global_blocks.is_empty()).then(GlobalLayerMask::default),
        global_blocks,
        layer_mask_trailing: Vec::new(),
        image_data,
        write_as_psb: false,
    };
    if opts.size_limit_psb
        && let Some(warning) = fit_psd_size(&mut file, size_limit)
    {
        ex.warnings.push(warning);
    }
    sign_global_blocks(&mut file);
    (file, ex.warnings)
}

fn add_format_warnings(doc: &Document, opts: &PsdExportOptions, fmt: PixelFormat, big: bool, has_duotone: bool, warnings: &mut Vec<String>) {
    if big && !opts.force_psb {
        warnings.push("document exceeds 30000 px; written as PSB".into());
    }
    if fmt.mode != doc.mode && !has_duotone {
        warnings.push(format!("{:?} document written as {:?}", doc.mode, fmt.mode));
    }
}

struct MergedExport<'a> {
    header: Header,
    image_data: ImageData,
    extra: Vec<&'a photocraft_doc::AlphaChannel>,
    has_alpha: bool,
    quick_mask_id: Option<u16>,
    real_merged: bool,
}

fn prepare_merged_planes<'a>(
    doc: &'a Document,
    ex: &mut Ex<'_>,
    opts: &PsdExportOptions,
    ctl: &Interrupt,
    fmt: PixelFormat,
    duotone: bool,
    layers_share: f32,
) -> MergedExport<'a> {
    let sample = fmt.sample;
    let cc = fmt.mode.color_channels();
    let real_merged = opts.maximize_compatibility || ex.records.is_empty() || duotone;
    let (mut planes, has_alpha) = merged_image(doc, opts, ctl, &fmt, real_merged, layers_share);
    if !has_alpha {
        planes.truncate(cc * doc.size.area() as usize * sample.bytes());
    }
    let (extra, quick_mask_id) = append_extra_channels(doc, ex, &mut planes, has_alpha, sample);
    let channels = (cc + usize::from(has_alpha) + extra.len()) as u16;
    let mode = if duotone { PsdMode::Duotone } else { psd_mode(fmt.mode) };
    let header = Header::new(ex.version, doc.size.width, doc.size.height, channels, psd_depth(sample), mode);
    let compression = if sample == SampleType::F32 { Compression::Raw } else { opts.merged_compression };
    let image_data = ImageData::encode(compression, &planes, &header).or_else(|_| ImageData::encode(Compression::Raw, &planes, &header)).unwrap_or(ImageData {
        compression: Compression::Raw,
        data: planes,
        stored: None,
    });
    let image_data = match &ex.stage {
        Some(stage) => stage.image(image_data),
        None => image_data,
    };
    ctl.progress(1.0);
    MergedExport { header, image_data, extra, has_alpha, quick_mask_id, real_merged }
}

fn append_extra_channels<'a>(
    doc: &'a Document,
    ex: &mut Ex<'_>,
    planes: &mut Vec<u8>,
    has_alpha: bool,
    sample: SampleType,
) -> (Vec<&'a photocraft_doc::AlphaChannel>, Option<u16>) {
    let cc = ex.cc;
    let max_extra = 56 - cc - usize::from(has_alpha);
    if doc.channels.len() > max_extra {
        ex.warnings.push(format!("only {max_extra} alpha channels fit in PSD; the rest were dropped"));
    }
    let mut extra: Vec<_> = doc.channels.iter().take(max_extra).collect();
    let quick_mask_id = match &doc.quick_mask {
        Some(q) if extra.len() < max_extra => {
            extra.push(q);
            Some((cc + usize::from(has_alpha) + extra.len() - 1) as u16)
        }
        Some(_) => {
            ex.warnings.push("Quick Mask was dropped because the PSD channel limit was reached".into());
            None
        }
        None => None,
    };
    let canvas = doc.bounds();
    for channel in &extra {
        let surface = if channel.surface.format() != ex.mask_fmt { channel.surface.convert(ex.mask_fmt) } else { channel.surface.clone() };
        let mut bytes = surface.to_interleaved(canvas);
        if channel.spot.is_some() {
            crate::channel_map::photoshop_spot_plane(&mut bytes, sample);
        }
        planes.extend(deinterleave(&bytes, 1, sample, &[false]).remove(0));
    }
    (extra, quick_mask_id)
}

fn merged_image(doc: &Document, opts: &PsdExportOptions, ctl: &Interrupt, fmt: &PixelFormat, real_merged: bool, layers_share: f32) -> (Vec<u8>, bool) {
    if !real_merged {
        return (placeholder_planes(doc, fmt), false);
    }
    // Merged composite, rendered and encoded in bands (no full-size float composite). Matting
    // against white only changes pixels with alpha < 1; if some are slightly translucent but
    // all round to opaque (so no alpha channel is written), encode once more without the matte.
    let merged_end = layers_share + (1.0 - layers_share) * MERGED_RENDERED;
    let (mut planes, has_alpha, translucent) =
        crate::with_span(ctl, layers_share, merged_end, |ctl| merged_planes(doc, fmt, cmyk_of(fmt), opts.merged_matte, ctl));
    if !has_alpha && translucent && opts.merged_matte {
        planes = merged_planes(doc, fmt, cmyk_of(fmt), false, &Interrupt::cancel_only(&|| ctl.cancelled())).0;
    }
    (planes, has_alpha)
}

fn index_layer_ids_and_text(doc: &Document, ex: &mut Ex<'_>) {
    // Assign layer ids up front (stable across round trips): keep unique
    // `psd_id`s, number the rest after them; dividers come after all.
    {
        let walk = doc.walk();
        let mut used = std::collections::HashSet::new();
        for (_, _, l) in &walk {
            if let Some(id) = l.psd_id
                && used.insert(id)
            {
                ex.layer_ids.insert(l.id, id);
            }
        }
        let mut next = 1u32;
        for (_, _, l) in &walk {
            if let std::collections::hash_map::Entry::Vacant(e) = ex.layer_ids.entry(l.id) {
                while used.contains(&next) {
                    next += 1;
                }
                used.insert(next);
                e.insert(next);
            }
        }
        ex.next_id = used.iter().copied().max().unwrap_or(0);
        ex.used_ids = used;
        // Text objects' number in the generated `Txt2` (#1348): a preserved `TySh` keeps the
        // number it already names — its `Txt2` object must sit at that slot for `apply_txt2` —
        // and new layers get numbers past every kept one and every object in the file's `Txt2`.
        // Kept numbers are claimed first: a layer added below others must not take a number a
        // layer above it keeps, or each of those would be renumbered onto its neighbour's object
        // and take its style (#7773); nor may it land on a deleted layer's object.
        let mut used_txt = std::collections::HashSet::new();
        ex.text_index = Default::default();
        let mut fresh = Vec::new();
        for (_, _, l) in &walk {
            let LayerContent::Text(t) = &l.content else {
                continue;
            };
            match t.psd_raw.as_deref().and_then(|d| photocraft_text::psd::text_index(d)) {
                Some(i) if used_txt.insert(i) => {
                    ex.text_index.insert(l.id, i);
                }
                _ => fresh.push(l.id),
            }
        }
        let objects =
            doc.metadata.psd_global_blocks.iter().find(|(_, key, _)| key == b"Txt2").map_or(0, |(_, _, d)| photocraft_text::psd::txt2_object_count(d));
        let mut next_txt = used_txt.iter().max().map_or(0, |m| m + 1).max(i32::try_from(objects).unwrap_or(i32::MAX));
        if next_txt.saturating_add(fresh.len() as i32) > photocraft_text::psd::MAX_TEXT_INDEX + 1 {
            next_txt = 0;
        }
        for id in fresh {
            while used_txt.contains(&next_txt) {
                next_txt += 1;
            }
            used_txt.insert(next_txt);
            ex.text_index.insert(id, next_txt);
        }
    }
}

/// PSD mask parameters for a user mask's and a vector mask's (density, feather); `None` when
/// every value is the default (density 1, feather 0).
pub(super) fn mask_parameters(user: Option<(f32, f32)>, vector: Option<(f32, f32)>) -> Option<MaskParameters> {
    let density = |v: Option<(f32, f32)>| v.and_then(|(d, _)| (d < 1.0).then(|| q255(d)));
    let feather = |v: Option<(f32, f32)>| v.and_then(|(_, f)| (f.is_finite() && f > 0.0).then_some(f64::from(f)));
    let p =
        MaskParameters { flags: 0, user_density: density(user), user_feather: feather(user), vector_density: density(vector), vector_feather: feather(vector) };
    let flags = u8::from(p.user_density.is_some())
        | u8::from(p.user_feather.is_some()) << 1
        | u8::from(p.vector_density.is_some()) << 2
        | u8::from(p.vector_feather.is_some()) << 3;
    (flags != 0).then_some(MaskParameters { flags, ..p })
}

/// fork(live-effects, smart-objects-io): `doc` with every layer whose live filters show baked into a pixel layer of what it shows,
/// so Photoshop sees the same picture; `None` when no layer has any (UPSTREAM.md › Live Effects).
fn bake_live_filters(doc: &Document, warnings: &mut Vec<String>) -> Option<Document> {
    fn any(layers: &[photocraft_doc::Layer]) -> bool {
        layers
            .iter()
            .any(|l| l.live_view().is_some() || smart_with_styles(l) || smart_stage_masks(l) || l.effects.live.is_some() || l.children().is_some_and(any))
    }
    /// A smart object whose filter stack holds a layer effect: Photoshop can't show that, so it
    /// gets the pixels the stack shows.
    fn smart_with_styles(l: &photocraft_doc::Layer) -> bool {
        matches!(&l.content, photocraft_doc::LayerContent::Smart(sm) if sm.cache.is_some() && sm.smart_filters.iter().any(|f| f.command == photocraft_doc::STYLE_STAGE))
    }
    /// A stack of only layer effects (no filters, no painted masks) goes to Photoshop as its
    /// ordinary, editable layer effects (in Photoshop's own order).
    fn styles_only(l: &photocraft_doc::Layer) -> Option<Vec<photocraft_doc::Effect>> {
        let sm = l.effects.live.as_deref()?;
        if sm.filter_mask.is_some() || !sm.filters_enabled {
            return None;
        }
        if !l.effects.stage_masks.iter().all(|(_, m)| white(m)) {
            return None;
        }
        sm.smart_filters
            .iter()
            .filter(|f| f.visible)
            .map(|f| {
                if f.command != "layer.liveEffects.style" || f.opacity < 1.0 || f.blend != photocraft_color::BlendMode::Normal {
                    return None;
                }
                serde_json::from_value(f.params.get("fx")?.clone()).ok()
            })
            .collect()
    }
    /// A smart object with an effect mask painted: Photoshop shows its filters without it.
    fn smart_stage_masks(l: &photocraft_doc::Layer) -> bool {
        matches!(l.content, photocraft_doc::LayerContent::Smart(_)) && l.effects.stage_masks.iter().any(|(_, m)| !white(m))
    }
    /// The same effects, in any order.
    fn same_effects(a: &[photocraft_doc::Effect], b: &[photocraft_doc::Effect]) -> bool {
        let mut rest: Vec<&photocraft_doc::Effect> = b.iter().collect();
        a.len() == b.len()
            && a.iter().all(|e| match rest.iter().position(|r| *r == e) {
                Some(i) => {
                    rest.remove(i);
                    true
                }
                None => false,
            })
    }
    fn bake(doc: &Document, layers: &mut [photocraft_doc::Layer], warnings: &mut Vec<String>) {
        for l in layers {
            // fork(live-effects, smart-objects-io): a baked render already shows the layer at its Fill (UPSTREAM.md › Fill hides
            // the layer, not its Effects).
            let fill_baked = l.fill_in_stack();
            // fork(live-effects, smart-objects-io): a group with Effects is written as their pixels; Photo keeps the group as it
            // is, children unbaked (UPSTREAM.md › Live Effects).
            let pristine = (l.is_group() && l.live_view().is_some() && styles_only(l).is_none()).then(|| l.clone());
            if let Some(ch) = l.children_mut() {
                bake(doc, ch, warnings);
            }
            if let Some(fx) = styles_only(l) {
                // An opened file's effects, unchanged: its own block goes back verbatim, in
                // Photoshop's order, with whatever Photo doesn't read in it.
                let raw = l.effects.psd_raw.as_ref().and_then(|r| crate::effects_map::parse_lfx2(r)).map(|(_, items)| items);
                match raw {
                    Some(items) if l.effects.items.is_empty() && same_effects(&items, &fx) => l.effects.items = items,
                    _ => {
                        // The list is bottom first, Photoshop's top first.
                        l.effects.items.extend(fx.into_iter().rev());
                        l.effects.psd_raw = None;
                    }
                }
                l.effects.live = None;
                l.effects.stage_masks.clear();
                continue;
            }
            if smart_with_styles(l)
                && let photocraft_doc::LayerContent::Smart(sm) = &l.content
                && let Some(shown) = sm.cache.clone()
            {
                let original = l.clone();
                let masked = l.masks_in_stack();
                l.content = photocraft_doc::LayerContent::Raster(shown);
                if fill_baked {
                    l.fill_opacity = 1.0;
                }
                l.psd_blocks.retain(|(k, _)| !matches!(k, b"SoLd" | b"PlLd" | b"SoLE"));
                if masked {
                    l.mask = None;
                    l.vector_mask = None;
                }
                l.effects.stage_masks.clear();
                keep_original(doc, &original, l);
                continue;
            }
            if smart_stage_masks(l) {
                let original = l.clone();
                // Written as the smart object it is; Photo keeps the effect masks for itself.
                l.effects.stage_masks.clear();
                keep_original(doc, &original, l);
                continue;
            }
            // fork(live-effects, smart-objects-io): filters Photoshop knows go to it as a Smart Object with Smart Filters, its
            // contents the layer (or the group's layers) as they are: still editable there.
            if let Some(shown) = l.live_view().cloned()
                && !(fill_baked && l.fill_opacity < 1.0)
                && let Some(sm) = as_smart_object(doc, pristine.as_ref().unwrap_or(l), shown, false)
            {
                let original = pristine.clone().unwrap_or_else(|| l.clone());
                l.content = photocraft_doc::LayerContent::Smart(sm);
                if l.blend == photocraft_color::BlendMode::PassThrough {
                    l.blend = photocraft_color::BlendMode::Normal;
                }
                hr_drop_content_blocks(l);
                l.effects.live = None;
                l.effects.stage_masks.clear();
                keep_original(doc, &original, l);
                continue;
            }
            if let Some(shown) = l.live_view().cloned() {
                let original = pristine.unwrap_or_else(|| l.clone());
                // The masks are in what the layer shows (they cut it before its effects).
                if l.masks_in_stack() {
                    l.mask = None;
                    l.vector_mask = None;
                }
                l.content = photocraft_doc::LayerContent::Raster(shown);
                if fill_baked {
                    l.fill_opacity = 1.0;
                }
                // A pixel layer has no pass-through (the group's Effects render it isolated).
                if l.blend == photocraft_color::BlendMode::PassThrough {
                    l.blend = photocraft_color::BlendMode::Normal;
                }
                hr_drop_content_blocks(l);
                warnings.push(hr_as_pixels_warning(&l.name));
                l.effects.live = None;
                l.effects.stage_masks.clear();
                keep_original(doc, &original, l);
                continue;
            }
            if l.effects.live.is_some() {
                // A hidden stack: the layer shows as it is, and Photo keeps the stack.
                let original = l.clone();
                l.effects.live = None;
                l.effects.stage_masks.clear();
                keep_original(doc, &original, l);
            }
        }
    }
    if !any(&doc.layers) {
        return None;
    }
    let mut d = doc.clone();
    bake(doc, &mut d.layers, warnings);
    Some(d)
}

fn white(m: &photocraft_doc::LayerMask) -> bool {
    !m.enabled || (m.surface.tile_count() == 0 && m.surface.default_pixel().first().is_some_and(|v| *v >= 1.0))
}

/// fork(live-effects, smart-objects-io): layer `l` (live filters only, each one Photoshop has, no effect masks painted, no
/// channel limits) as a Smart Object whose contents are the layer itself (a group: its
/// layers), the filters its Smart Filters and `shown` its pixels. `None` when Photoshop
/// couldn't show the same stack.
///
/// fork(live-effects, smart-objects-io): layer effects before the first filter go on the layer inside (Photoshop draws them
/// before the Smart Filters); effects after or between filters can't be written that way: `None`.
fn as_smart_object(
    doc: &Document,
    l: &photocraft_doc::Layer,
    shown: photocraft_raster::Surface,
    styles_alone: bool,
) -> Option<photocraft_doc::SmartObject> {
    let live = l.effects.live.as_deref()?;
    if !live.filters_enabled || !l.effects.stage_masks.iter().all(|(_, m)| white(m)) || matches!(l.content, photocraft_doc::LayerContent::Smart(_)) {
        return None;
    }
    let style = |f: &photocraft_doc::SmartFilter| -> Option<Option<photocraft_doc::Effect>> {
        if f.command != "layer.liveEffects.style" {
            return Some(None);
        }
        if f.opacity < 1.0 || f.blend != photocraft_color::BlendMode::Normal {
            return None;
        }
        serde_json::from_value(f.params.get("fx")?.clone()).ok().map(Some)
    };
    let mut before = Vec::new();
    let mut filters = Vec::new();
    for f in &live.smart_filters {
        // fork(vector-effects): drawn as real shapes already (UPSTREAM.md › Vector-native effects).
        if photocraft_doc::is_vector_filter(f) {
            continue;
        }
        if let Some(fx) = style(f)? {
            // A hidden effect shows nothing; Photoshop's list has no place for it here.
            if !f.visible {
                continue;
            }
            // `shown` holds an effect after the filters already: Photoshop would draw it twice.
            // The engine splits such a list first ([`hr_as_smart_object`]).
            if !filters.is_empty() {
                return None;
            }
            before.push(fx);
            continue;
        }
        if f.params.as_object().is_some_and(|o| o.contains_key("__hrChannels")) {
            return None;
        }
        let mut f = f.clone();
        if let Some(o) = f.params.as_object_mut() {
            o.retain(|k, _| !k.starts_with("__hr"));
        }
        crate::smart_map::item_for_filter(&f).ok()?;
        filters.push(f);
    }
    // Effects alone are only put in a Smart Object to keep their order (`hr_as_smart_object`).
    if (filters.is_empty() && !styles_alone) || (!before.is_empty() && l.is_group()) {
        return None;
    }
    let mut inner = l.clone();
    before.reverse(); // the stack is bottom first, Photoshop's list top first
    inner.effects = photocraft_doc::Effects { enabled: true, items: before, ..Default::default() };
    inner.mask = None;
    inner.vector_mask = None;
    inner.opacity = 1.0;
    inner.fill_opacity = 1.0;
    inner.visible = true;
    inner.clipped = false;
    inner.psd_blocks.retain(|(k, _)| *k != crate::hr_psd_layers::KEY);
    let mut mini = Document::new(l.name.clone(), doc.size, doc.mode, doc.depth);
    mini.icc_profile = doc.icc_profile.clone();
    mini.global_light = doc.global_light;
    mini.patterns = doc.patterns.clone();
    mini.layers = match inner.children() {
        Some(children) => children.to_vec(),
        None => {
            if inner.blend == photocraft_color::BlendMode::PassThrough {
                inner.blend = photocraft_color::BlendMode::Normal;
            }
            vec![inner]
        }
    };
    let bytes = crate::export(&mini, "psd", &Default::default()).ok()?.bytes;
    let name: String = l.name.chars().filter(|c| !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')).take(60).collect();
    let source = photocraft_doc::SmartSource::Embedded {
        file_name: format!("{}.psd", if name.trim().is_empty() { "Layer" } else { name.trim() }),
        bytes: std::sync::Arc::new(bytes),
    };
    let mut sm = photocraft_doc::SmartObject::new(source, photocraft_doc::Affine::IDENTITY, Some(shown));
    sm.smart_filters = filters;
    sm.filter_mask = live.filter_mask.clone();
    Some(sm)
}

/// Photo's own layer goes along in a private block, so reopening the PSD in Photo gets it back
/// (`hr_psd_layers`).
fn keep_original(doc: &Document, original: &photocraft_doc::Layer, written: &mut photocraft_doc::Layer) {
    if let Some(block) = crate::hr_psd_layers::embed(doc, original, written) {
        written.psd_blocks.retain(|(k, _)| *k != crate::hr_psd_layers::KEY);
        written.psd_blocks.push(block);
    }
}

/// fork(live-effects): what a save says about a layer Photoshop only gets as pixels.
pub fn hr_as_pixels_warning(name: &str) -> String {
    format!("\"{name}\" is saved as pixels, because Photoshop can't show its effects")
}

/// fork(live-effects, smart-objects-io): drop the blocks that say what a layer's content was (text,
/// shape, fill, group): it is written as pixels or a Smart Object now.
pub fn hr_drop_content_blocks(l: &mut photocraft_doc::Layer) {
    l.psd_blocks.retain(|(k, _)| {
        !matches!(k, b"TySh" | b"lsct" | b"lsdk" | b"artb" | b"artd" | b"abdd" | b"vscg" | b"vstk" | b"vogk" | b"SoCo" | b"GdFl" | b"PtFl")
    });
}

/// fork(live-effects, smart-objects-io): layer `l` with the lower part of its Effects list (`low`)
/// inside a Smart Object that shows `px`, and `high` (top first) as the Smart Object's own layer
/// effects, which Photoshop draws after everything inside. Imagine's own layer goes along.
/// `None` when Photoshop couldn't show `low` that way.
pub fn hr_as_smart_object(
    doc: &Document,
    l: &photocraft_doc::Layer,
    low: &[&photocraft_doc::SmartFilter],
    px: photocraft_raster::Surface,
    high: Vec<photocraft_doc::Effect>,
) -> Option<photocraft_doc::Layer> {
    let mut lower = l.clone();
    lower.filter_stack_mut()?.smart_filters = low.iter().map(|f| (*f).clone()).collect();
    let mut w = l.clone();
    if let photocraft_doc::LayerContent::Smart(sm) = &mut lower.content {
        // Already one: it keeps its contents and the filters Photoshop knows.
        for f in &mut sm.smart_filters {
            if let Some(o) = f.params.as_object_mut() {
                o.retain(|k, _| !k.starts_with("__hr"));
            }
            crate::smart_map::item_for_filter(f).ok()?;
        }
        sm.cache = Some(px);
        w.content = lower.content;
    } else {
        w.content = photocraft_doc::LayerContent::Smart(as_smart_object(doc, &lower, px, true)?);
        hr_drop_content_blocks(&mut w);
    }
    if w.blend == photocraft_color::BlendMode::PassThrough {
        w.blend = photocraft_color::BlendMode::Normal;
    }
    w.effects = photocraft_doc::Effects { enabled: true, items: high, ..Default::default() };
    keep_original(doc, l, &mut w);
    Some(w)
}

#[cfg(test)]
mod pattern_failure_tests {
    use super::*;
    use photocraft_doc::Pattern;
    use photocraft_geom::Size;
    use photocraft_raster::Surface;
    use std::sync::Arc;

    #[test]
    fn warning_free_export_refuses_shared_pattern_budget_loss_in_every_export_path() {
        // Each tiny pattern takes 16 dense bytes. The second fits by itself but cannot
        // share a 16-byte file allowance with the first: no huge allocation is needed.
        for mode in [ColorMode::Rgb, ColorMode::Multichannel, ColorMode::Bitmap] {
            let mut doc = Document::new("Pattern admission", Size::new(1, 1), mode, SampleType::U8);
            for name in ["Retained first", "Refused second"] {
                let mut surface = Surface::new(PixelFormat::RGBA8);
                surface.fill_rect(photocraft_geom::Rect::new(0, 0, 2, 2), &[0.25, 0.5, 0.75, 1.]);
                doc.patterns.push(Pattern { id: name.into(), name: name.into(), width: 2, height: 2, surface });
            }
            let before = doc.clone();
            let error = document_to_psd_with_pattern_limit(&doc, 16).unwrap_err();
            assert!(matches!(error, crate::IoError::Unsupported(_)), "{mode:?}: {error}");
            let error = error.to_string();
            assert!(error.contains("Refused second") && error.contains("memory budget"), "{mode:?}: {error}");
            assert_eq!(doc, before, "refusal must leave every native pattern intact");

            let file = document_to_psd_with_pattern_limit(&doc, 32).unwrap();
            let mut restored = doc.clone();
            restored.metadata.psd_global_blocks = file.global_blocks.iter().map(|b| (b.signature, b.key, Arc::new(b.data.clone()))).collect();
            assert_eq!(crate::pattern_map::from_global_blocks(&restored), doc.patterns, "{mode:?}: sufficient allowance keeps both patterns");

            // The public warning-enabled API continues to return a complete model when
            // these ordinary patterns fit the production allowance.
            let (_, warnings) = document_to_psd_with(&doc, &PsdExportOptions::default());
            assert!(!warnings.iter().any(|warning| warning.contains("omitted from PSD/PSB")), "{mode:?}: {warnings:?}");
        }
    }
}
