#![allow(clippy::unwrap_used)]
use std::io::Cursor;
use weavr_app_model::program_icon::of;

type Numbered = Vec<(u32, Vec<u8>)>;

/// A program with nothing in it but resources: a version that says `about`, and icons of these
/// sizes, whose picture is their size.
fn program(about: &str, sizes: &[u8]) -> Vec<u8> {
    const ADDRESS: u32 = 0x1000;
    let wide = about.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
    let mut group = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    for (i, size) in sizes.iter().enumerate() {
        group.extend([*size, *size, 0, 0, 1, 0, 32, 0, 1, 0, 0, 0, i as u8 + 1, 0]);
    }
    let icons = sizes.iter().enumerate().map(|(i, size)| (i as u32 + 1, vec![*size]));
    let kinds: [(u32, Numbered); 3] = [(3, icons.collect()), (14, vec![(1, group)]), (16, vec![(1, wide)])];

    let mut data = Vec::new();
    let directory = |data: &mut Vec<u8>, ids: Vec<u32>| {
        let at = data.len();
        data.extend([0; 12]);
        data.extend((0u16).to_le_bytes());
        data.extend((ids.len() as u16).to_le_bytes());
        for id in &ids {
            data.extend(id.to_le_bytes());
            data.extend([0; 4]);
        }
        at
    };
    let put = |data: &mut Vec<u8>, at: usize, value: u32| data[at..at + 4].copy_from_slice(&value.to_le_bytes());
    let root = directory(&mut data, kinds.iter().map(|(kind, _)| *kind).collect());
    for (k, (_, list)) in kinds.iter().enumerate() {
        let of_kind = directory(&mut data, list.iter().map(|(id, _)| *id).collect());
        put(&mut data, root + 16 + k * 8 + 4, 0x8000_0000 | of_kind as u32);
        for (n, (_, bytes)) in list.iter().enumerate() {
            let languages = directory(&mut data, vec![0x409]);
            put(&mut data, of_kind + 16 + n * 8 + 4, 0x8000_0000 | languages as u32);
            let leaf = data.len();
            put(&mut data, languages + 16 + 4, leaf as u32);
            data.extend((ADDRESS + leaf as u32 + 16).to_le_bytes());
            data.extend((bytes.len() as u32).to_le_bytes());
            data.extend([0; 8]);
            data.extend(bytes);
        }
    }

    let mut file = vec![0; 64];
    file[..2].copy_from_slice(b"MZ");
    file[0x3C] = 64;
    file.extend(b"PE\0\0");
    file.extend([0x64, 0x86, 1, 0]);
    file.extend([0; 12]);
    file.extend([240, 0, 0, 0]);
    let mut optional = vec![0; 240];
    optional[..2].copy_from_slice(&[0x0B, 0x02]);
    optional[112 + 16..112 + 20].copy_from_slice(&ADDRESS.to_le_bytes());
    file.extend(optional);
    let mut section = vec![0; 40];
    section[12..16].copy_from_slice(&ADDRESS.to_le_bytes());
    section[16..20].copy_from_slice(&(data.len() as u32).to_le_bytes());
    section[20..24].copy_from_slice(&512u32.to_le_bytes());
    file.extend(section);
    file.resize(512, 0);
    file.extend(data);
    file
}

#[test]
fn the_smallest_icon_that_is_sharp_is_taken() {
    let ico = of(&mut Cursor::new(program("ProductName Some Tool", &[16, 64, 32, 0])), "Some Tool").unwrap();
    assert_eq!(ico[..8], [0, 0, 1, 0, 1, 0, 32, 32]);
    assert_eq!(ico[18..], [22, 0, 0, 0, 32]);
    let ico = of(&mut Cursor::new(program("Some Tool", &[16, 24])), "Some Tool").unwrap();
    assert_eq!(ico[22..], [24], "or else the largest");
}

/// A tool can be packed into a runtime that brings its own icon.
#[test]
fn an_icon_that_may_be_of_somebody_else_is_not_taken() {
    assert_eq!(of(&mut Cursor::new(program("A Runtime", &[32])), "Some Tool"), None);
    assert_eq!(of(&mut Cursor::new(program("Some Tool", &[])), "Some Tool"), None);
}

#[test]
fn a_broken_file_gives_none() {
    let whole = program("Some Tool", &[32]);
    for length in 0..whole.len() {
        assert_eq!(of(&mut Cursor::new(&whole[..length]), "Some Tool"), None, "{length}");
    }
    for at in 0..whole.len() {
        let mut changed = whole.clone();
        changed[at] ^= 0xFF;
        let _ = of(&mut Cursor::new(changed), "Some Tool");
    }
    assert_eq!(of(&mut Cursor::new(b"#!/bin/sh"), "Some Tool"), None);
}
