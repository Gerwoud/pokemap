//! The commands of the Generation 5 scripts: how long each one's arguments are (script5.rs reads
//! the scripts themselves). Black 2 and White 2 renumbered the later commands, and give some maps
//! commands of their own, from 1000 on.

/// The first command that belongs to the map it's used on.
pub const FIRST_OWN: u16 = 1000;

/// Each command's arguments, from command 0: h a 16-bit number (or a variable, from 0x4000 on),
/// w a 32-bit one, b a byte, "." none. "-" is a command no script of the games uses.
pub const ARGS: &str = "\
    . - . h w . h - h h h - - - - - h h - hh - - - - - hh - - h . w bw \
    - h h h h hh hh hh hh hh hh hh - - . . . . . h hh hh . h hb . hhhh h hhhhh hhhh . . \
    hh . . hh . - - h hhhhhh hhhhhh hb . b bh bhhb bh bh bh bh bh bh - bh bh - - bh bh bhh bbh bh bh \
    bh bh - bh hw . hh hhh hh hhhhhh hh h h hhhhh h hh hhhhh - - hh . h hhhh . h hhh h hhhh hhh - h hh \
    h . hh h h hhh hhhh hhh hhh - hh h . h . - - - hh hh hhhh h h hh h - - - - - . h \
    . h hh h h hh h . . h . hh . - - hhh . . bhbhb hhhh . hhh hhh hhh hhh hh hh hh h hh hhhh hhhh \
    - hhh hhhh . hhhhh . h . h - - hh h h h h hh hh h h hh hh h - hh h hhh . hhhhh hh hh hhh \
    h h h . h hh hh h hh h h h . . h h h h hh hh hh hh hh h hh h h hh hh hhh hh hh \
    h hh hh hh . hhh h hhh hh hhhh hhh hhh hhhh hh hhhhhhhhh hhh hhh hhh hh hh hh hhh hh hh hhh - hhhh hhh hhh h h hh \
    hh hh - - hh . hhhh hhhh h hh h hhh h hhhh hhh h . . h - . . hh h hhh h h h . . . . \
    . . . hhwwwwh h . hh h hhhhhhhh hh . . - hh hhh hh h hh . h hh h h . hh . hhhh h . h . h \
    h . . - hh h . hb h bhh hbh hhhh h h hh . h . . h h h h . hhh . . h h . . hh \
    h h h - - h h h h h . . h h h hhhhhhhh h h h h h h . hh h h hh h h . h h \
    h h h h h . . hh hh hhhh hhhh h . . . . - . . - . . . . . hh hh . h hh hh hhh \
    . bh . . hh . hhh . . hh - w . h hh hhh . h . hhh . . h h hh h hh h hh hh hh hhh \
    hhhh h h h hh hhh hhh hhh hh hh hhhh hhhh hhhhh hhhh hh hh hh hh . hhhh . . hhh hhhhhh . . . h hhh hh hh . \
    h - h h hh h h hh h hhhh hhhh hh hhhh hhhh hh hhh hhhh . h hhh hh hh h - h h - - hh . h . \
    hhhh hhhhhh hhhh h h hhh h hhhh hh hh h hh hh hh . hh h h hh hh hh h hh hhh h h hh hh . hh hh . \
    h h hh hh h hh h hhhh hh hhhh hh h h hh . . . hhh . hh h hhhhhh hhh . . h hhhhh hhhh hhhhhh h . . \
    . \
";

/// The same for Black 2 and White 2, read from the code behind each command.
pub const ARGS_2: &str = "\
    . . . h w . h h h h h . . . . . h h hh hh b bw b b b hh hh h h . w bw bw h h h h hh hh hh hh hh hh hh hh hh . \
    . . . . h hh hh . h hb . hhhh h hhhhh hhhh . . hh . . hh . hbh . h hhhhhh hhhhhh hb . b bh bhhb bh bh bh bh \
    bh bh bh bh bh bh bh bh bh bhh bbh bh bh bh bh bh bh hw . hh hhh hh hhhhhh hh h h hhhhh h hh hhhhh hhh hhhh \
    hh . h hhhh . h hhh h hhhh hhh hhhh h hh h . hh h h hhh hhhh hhh hhh - hh h . h . h h - hh hh hhhh h h hh h - \
    - hh - - . h . h hh h h hh h . . h . hh . bhbh bhbh hhh . . bhbhb hhhh . hhh hhh hhh hhh hh hh hh h hh hhhh \
    hhhh hhhhh hhh hhhh . hhhhh . h . h . h hh h h h h hh hh h h hh hh h h hh h hhh . hhhhh hh hh hhh h h h . h \
    hh hh h hh h h h . . h h h h hh hh hh hh hh h hh h h hh hh hhh hh hh h hh hh hh . hhh h hhhh hh hhhh hhh hhh \
    hhhh hh hhhhhhhhh hhh hhh hhh hh hh hh hhh hh hh hhh hhh hhhh hhh hhh h h hh hh hh hhhh hhhhhhhhh hh . hhhh \
    hhhh h hh h hhh h hhhh hhh h . . h - . . hh h hhh h h h . . . . . . . hhwwwwh h . hh h hhhhhhhh hh . . . hh \
    hhh hh h hh . h hh hh h h . h . h h . . . hh h . hb h bhh hbh hhhh h h hh - - - . - h - h - hhh . . h h . . \
    hh h h - - - - - - - - . h - - - - hh h h h h h - - - - - h h . h h h h - - - hhhh h . . . . . . - . . . . . \
    hh hh . h hh hh hhh - - - - - - - - - - - w . h hh hhhh . h . hhh . . h h hh hh hhhh hh hhh hhh hhh hh hh \
    hhhh hhhh hhhhh hhhh hh hh hhh hh . hhhh . . hhh hhhhhh . . . h hhh hh hh . h h h h hh h h hh h hhhh hhhh hh \
    hhhh hhhh hh hhh hhhh . h hhh hh hh h h h h b b hh . h . hhhh hhhhhh hhhh h h hhh h hhhh hh hh h hh hh hh . \
    hhb h h hh hh hh h hh hhh h h hh hh - hh hh - h h hh hh h hh h hhhh hh hhhh hh h h hh . . . hhh . hh h - - - \
    h h hhhhh hhhh hhhhhh h . . . hh hhhhhh hhhhh hh h b - - - - - - h . hhh h - h - - hh h hh h h . h . - - bh \
    bh bh - - hh hh h . bhh hh . hhh . hh hhhh hh hhh hh hh - - - - hh hhh - - - - hh . - - h h b h h h hh . . \
    hhhh bh bh bh b - - hh h hh h . . . h . h . . - - . - h h h h hh hh hh hh hh h . . h . hh h hhhhh - hh - h h \
    . h . . - - h h - - - hhhh . h . hh h hh - hh h hh h hh hhh h h h - . - . - hhhh . - hh hh hhhhhh - - hh hh h \
    - h hh \
";

/// The commands a few maps of Black 2 and White 2 have to themselves: the maps' numbers, and the
/// arguments from command 1000 on.
pub const OWN_2: [(&[u16], &str); 16] = [
    (&[66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76], ". hh . hhhh"),
    (&[52], "h . hh hh hhhh ."),
    (&[140, 141, 142, 143, 144], "h h h h . h . . hh . h h . . h . . . . h h ."),
    (&[381], ". bh"),
    (&[241, 242, 243, 244, 245], ". h"),
    (&[192], ". . h h h . hh hh h h h h h h h h h . hhh h h - hh hhh h h h h h h . hhh hhh . . . . . h . . hh . . \
        bh . h h h hh h hh h hh . ."),
    (&[193], ". . h h h . . . h h h h h h h h h . hhh h . - . . h . . h . . . . h hh bh . . . . . h hh h h bh b . \
        h . . . . h hh . hh h . . h h"),
    (&[490, 491], ". . hh hh hh hh h hhhh hhh hhhh hhh . . h h hhh hhh hhh hhhh hhh . hh hhhhh hh hhhh h . hh hh hhh \
        hh hh hhh hhh hhh hhh . h hh h"),
    (&[478, 479, 480, 481, 482, 483, 484, 485, 486, 487, 492, 493], ". hhh - . h h h . h hh h hh h h hh hh hh h hh h h h hh h hhh . hh hh h h . h"),
    (&[566, 567, 568, 574], "hhh hh h hh h bh hhh hh h hh hh . . h h hhh h hh hh hhh hh h h h hhhh hh ."),
    (&[573], "h ."),
    (&[561, 564, 553, 563, 558, 579, 580, 581, 582, 583], "h hh h h h h hh h h"),
    (&[1, 8, 20, 41, 65, 99, 109, 115, 122, 398, 407, 413, 425, 435, 443, 454, 460, 472, 602, 146], "h hh - - - hh . . hh h"),
    (&[604, 427, 139, 213], ". h h h h . hhh . - . h . . hhhhhh hhh . ."),
    (&[465, 463, 474], "hhh hhhh"),
    (&[565, 614, 53], "h h h . . h . ."),
];
