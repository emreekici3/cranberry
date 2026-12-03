use super::*;

fn put(image: &mut [u8], at: usize, bytes: &[u8]) {
    image[at..at + bytes.len()].copy_from_slice(bytes);
}

#[test]
fn fixed_point_keeps_the_smallest_progress() {
    assert_eq!(fixed(1.0), 65536);
    assert_eq!(fixed(LEAST_PROGRESS), 1);
    assert_eq!(fixed(-LEAST_PROGRESS), -1);
    assert_eq!(fixed(0.0), 0);
    assert_eq!(fixed(VELOCITY), 655_294_464);
}

#[test]
fn iohid_events_have_the_expected_form() {
    let began = iohid_events(PHASE_BEGAN, LEAST_PROGRESS, 0.0, 7);
    assert_eq!(began.len(), 28 + FLUID_SIZE as usize);
    assert_eq!(began[..8], 7u64.to_le_bytes());
    assert_eq!(began[24..28], 1u32.to_le_bytes());
    assert_eq!(began[28..32], FLUID_SIZE.to_le_bytes());
    assert_eq!(began[32..36], IOHID_FLUID_GESTURE.to_le_bytes());
    assert_eq!(began[36..40], (1u32 << 24).to_le_bytes());
    let ended = iohid_events(PHASE_ENDED, -LEAST_PROGRESS, -VELOCITY, 7);
    let fluid_end = 28 + FLUID_SIZE as usize;
    assert_eq!(ended.len(), fluid_end + VELOCITY_SIZE as usize);
    assert_eq!(ended[24..28], 2u32.to_le_bytes());
    assert_eq!(ended[fluid_end - 8..fluid_end - 4], [1, 0, 3, 0]);
    assert_eq!(ended[fluid_end - 4..fluid_end], (-1i32).to_le_bytes());
    assert_eq!(ended[fluid_end..fluid_end + 4], VELOCITY_SIZE.to_le_bytes());
    assert_eq!(ended[fluid_end + 12], 1);
}

#[test]
fn iohid_events_are_tagged_on_a_serialized_event() {
    let added = with_iohid_events(&[0, 0, 0, 2, 9], &[5, 6]).unwrap();
    assert_eq!(added, [0, 0, 0, 2, 9, 0, 2, 0x10, 0x6d, 5, 6]);
    assert_eq!(with_iohid_events(&[0, 0, 0, 3], &[5]), None);
}

#[test]
fn a_symbol_is_found_in_a_mach_o_image() {
    let mut image = vec![0u8; 512];
    put(&mut image, NCMDS_AT, &2u32.to_ne_bytes());
    let segment = HEADER_SIZE;
    put(&mut image, segment, &LC_SEGMENT_64.to_ne_bytes());
    put(&mut image, segment + 4, &72u32.to_ne_bytes());
    put(&mut image, segment + SEGNAME_AT, b"__LINKEDIT\0");
    put(&mut image, segment + VMADDR_AT, &0x1000u64.to_ne_bytes());
    put(&mut image, segment + FILEOFF_AT, &0x800u64.to_ne_bytes());
    let symtab = segment + 72;
    put(&mut image, symtab, &LC_SYMTAB.to_ne_bytes());
    put(&mut image, symtab + 4, &24u32.to_ne_bytes());
    put(&mut image, symtab + SYMOFF_AT, &0x100u32.to_ne_bytes());
    put(&mut image, symtab + NSYMS_AT, &2u32.to_ne_bytes());
    put(&mut image, symtab + STROFF_AT, &0x140u32.to_ne_bytes());
    // vmaddr - fileoff + slide is the start of the buffer.
    let slide = image.as_ptr() as isize - 0x800;
    let (table, strings) = (0x100, 0x140);
    put(&mut image, strings + 1, b"_other\0_wanted\0");
    put(&mut image, table, &1u32.to_ne_bytes());
    put(&mut image, table + N_VALUE_AT, &0x10u64.to_ne_bytes());
    put(&mut image, table + NLIST_SIZE, &8u32.to_ne_bytes());
    put(
        &mut image,
        table + NLIST_SIZE + N_VALUE_AT,
        &0x20u64.to_ne_bytes(),
    );
    let found = unsafe { find_in_image(image.as_ptr(), slide, c"_wanted") };
    assert_eq!(found, Some((slide + 0x20) as usize));
    let missing = unsafe { find_in_image(image.as_ptr(), slide, c"_nothing") };
    assert_eq!(missing, None);
}
