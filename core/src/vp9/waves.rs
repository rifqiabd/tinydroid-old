//! From frequencies back to samples. The steps are those of libvpx (see NOTICE): all decoders have to
//! round in the same places. Eight lines are done at once.
use std::array::from_fn;

/// Eight numbers of 16 bits
pub trait Lane: Copy {
    type W: Sum<N = Self>;
    const ZERO: Self;
    fn load(s: &[i16]) -> Self;
    fn add(self, o: Self) -> Self;
    fn sub(self, o: Self) -> Self;
    fn neg(self) -> Self;
    /// a * x + b * y
    fn rot(a: Self, b: Self, x: i16, y: i16) -> Self::W;
    /// Lines become columns.
    fn flip(v: [Self; 8]) -> [Self; 8];
    fn store(self, s: &mut [i16]);
    /// Round, and add them to the first `n` samples there
    fn onto(self, d: &mut [u8], n: usize, by: i32);
}
/// The same with 32 bits
pub trait Sum: Copy { type N; fn add(self, o: Self) -> Self; fn sub(self, o: Self) -> Self; fn round(self) -> Self::N; }

// parts of a circle, times 16384
const C: [i16; 32] = [16384, 16364, 16305, 16207, 16069, 15893, 15679, 15426, 15137, 14811, 14449, 14053, 13623, 13160, 12665, 12140, 11585, 11003, 10394, 9760, 9102, 8423, 7723, 7005, 6270, 5520, 4756, 3981, 3196, 2404, 1606, 804];
const C1: i16 = C[1]; const C2: i16 = C[2]; const C3: i16 = C[3]; const C4: i16 = C[4]; const C5: i16 = C[5]; const C6: i16 = C[6]; const C7: i16 = C[7]; const C8: i16 = C[8];
const C9: i16 = C[9]; const C10: i16 = C[10]; const C11: i16 = C[11]; const C12: i16 = C[12]; const C13: i16 = C[13]; const C14: i16 = C[14]; const C15: i16 = C[15]; const C16: i16 = C[16];
const C17: i16 = C[17]; const C18: i16 = C[18]; const C19: i16 = C[19]; const C20: i16 = C[20]; const C21: i16 = C[21]; const C22: i16 = C[22]; const C23: i16 = C[23]; const C24: i16 = C[24];
const C25: i16 = C[25]; const C26: i16 = C[26]; const C27: i16 = C[27]; const C28: i16 = C[28]; const C29: i16 = C[29]; const C30: i16 = C[30]; const C31: i16 = C[31];
#[inline(always)] fn dct4<L: Lane>(i: &[L; 4]) -> [L; 4] {
    let temp1 = L::rot(i[0], i[2], C16, C16); let temp2 = L::rot(i[0], i[2], C16, -C16); let step_0 = temp1.round(); let step_1 = temp2.round(); let temp1 = L::rot(i[1], i[3], C24, -C8); let temp2 = L::rot(i[1], i[3], C8, C24);
    let step_2 = temp1.round(); let step_3 = temp2.round(); let o_0 = step_0.add(step_3); let o_1 = step_1.add(step_2); let o_2 = step_1.sub(step_2); let o_3 = step_0.sub(step_3);
    [o_0, o_1, o_2, o_3]
}
#[inline(always)] fn dct8<L: Lane>(i: &[L; 8]) -> [L; 8] {
    let step1_0 = i[0]; let step1_2 = i[4]; let step1_1 = i[2]; let step1_3 = i[6]; let temp1 = L::rot(i[1], i[7], C28, -C4); let temp2 = L::rot(i[1], i[7], C4, C28); let step1_4 = temp1.round(); let step1_7 = temp2.round();
    let temp1 = L::rot(i[5], i[3], C12, -C20); let temp2 = L::rot(i[5], i[3], C20, C12); let step1_5 = temp1.round(); let step1_6 = temp2.round(); let temp1 = L::rot(step1_0, step1_2, C16, C16); let temp2 = L::rot(step1_0, step1_2, C16, -C16);
    let step2_0 = temp1.round(); let step2_1 = temp2.round(); let temp1 = L::rot(step1_1, step1_3, C24, -C8); let temp2 = L::rot(step1_1, step1_3, C8, C24); let step2_2 = temp1.round(); let step2_3 = temp2.round();
    let step2_4 = step1_4.add(step1_5); let step2_5 = step1_4.sub(step1_5); let step2_6 = step1_7.sub(step1_6); let step2_7 = step1_6.add(step1_7); let step1_0 = step2_0.add(step2_3); let step1_1 = step2_1.add(step2_2);
    let step1_2 = step2_1.sub(step2_2); let step1_3 = step2_0.sub(step2_3); let step1_4 = step2_4; let temp1 = L::rot(step2_6, step2_5, C16, -C16); let temp2 = L::rot(step2_5, step2_6, C16, C16); let step1_5 = temp1.round();
    let step1_6 = temp2.round(); let step1_7 = step2_7; let o_0 = step1_0.add(step1_7); let o_1 = step1_1.add(step1_6); let o_2 = step1_2.add(step1_5); let o_3 = step1_3.add(step1_4); let o_4 = step1_3.sub(step1_4);
    let o_5 = step1_2.sub(step1_5); let o_6 = step1_1.sub(step1_6); let o_7 = step1_0.sub(step1_7);
    [o_0, o_1, o_2, o_3, o_4, o_5, o_6, o_7]
}
#[inline(always)] fn dct16<L: Lane>(i: &[L; 16]) -> [L; 16] {
    let step1_0 = i[0]; let step1_1 = i[8]; let step1_2 = i[4]; let step1_3 = i[12]; let step1_4 = i[2]; let step1_5 = i[10]; let step1_6 = i[6]; let step1_7 = i[14]; let step1_8 = i[1]; let step1_9 = i[9]; let step1_10 = i[5];
    let step1_11 = i[13]; let step1_12 = i[3]; let step1_13 = i[11]; let step1_14 = i[7]; let step1_15 = i[15]; let step2_0 = step1_0; let step2_1 = step1_1; let step2_2 = step1_2; let step2_3 = step1_3; let step2_4 = step1_4;
    let step2_5 = step1_5; let step2_6 = step1_6; let step2_7 = step1_7; let temp1 = L::rot(step1_8, step1_15, C30, -C2); let temp2 = L::rot(step1_8, step1_15, C2, C30); let step2_8 = temp1.round(); let step2_15 = temp2.round();
    let temp1 = L::rot(step1_9, step1_14, C14, -C18); let temp2 = L::rot(step1_9, step1_14, C18, C14); let step2_9 = temp1.round(); let step2_14 = temp2.round(); let temp1 = L::rot(step1_10, step1_13, C22, -C10);
    let temp2 = L::rot(step1_10, step1_13, C10, C22); let step2_10 = temp1.round(); let step2_13 = temp2.round(); let temp1 = L::rot(step1_11, step1_12, C6, -C26); let temp2 = L::rot(step1_11, step1_12, C26, C6); let step2_11 = temp1.round();
    let step2_12 = temp2.round(); let step1_0 = step2_0; let step1_1 = step2_1; let step1_2 = step2_2; let step1_3 = step2_3; let temp1 = L::rot(step2_4, step2_7, C28, -C4); let temp2 = L::rot(step2_4, step2_7, C4, C28);
    let step1_4 = temp1.round(); let step1_7 = temp2.round(); let temp1 = L::rot(step2_5, step2_6, C12, -C20); let temp2 = L::rot(step2_5, step2_6, C20, C12); let step1_5 = temp1.round(); let step1_6 = temp2.round();
    let step1_8 = step2_8.add(step2_9); let step1_9 = step2_8.sub(step2_9); let step1_10 = step2_11.sub(step2_10); let step1_11 = step2_10.add(step2_11); let step1_12 = step2_12.add(step2_13); let step1_13 = step2_12.sub(step2_13);
    let step1_14 = step2_15.sub(step2_14); let step1_15 = step2_14.add(step2_15); let temp1 = L::rot(step1_0, step1_1, C16, C16); let temp2 = L::rot(step1_0, step1_1, C16, -C16); let step2_0 = temp1.round(); let step2_1 = temp2.round();
    let temp1 = L::rot(step1_2, step1_3, C24, -C8); let temp2 = L::rot(step1_2, step1_3, C8, C24); let step2_2 = temp1.round(); let step2_3 = temp2.round(); let step2_4 = step1_4.add(step1_5); let step2_5 = step1_4.sub(step1_5);
    let step2_6 = step1_7.sub(step1_6); let step2_7 = step1_6.add(step1_7); let step2_8 = step1_8; let step2_15 = step1_15; let temp1 = L::rot(step1_9, step1_14, -C8, C24); let temp2 = L::rot(step1_9, step1_14, C24, C8);
    let step2_9 = temp1.round(); let step2_14 = temp2.round(); let temp1 = L::rot(step1_10, step1_13, -C24, -C8); let temp2 = L::rot(step1_10, step1_13, -C8, C24); let step2_10 = temp1.round(); let step2_13 = temp2.round();
    let step2_11 = step1_11; let step2_12 = step1_12; let step1_0 = step2_0.add(step2_3); let step1_1 = step2_1.add(step2_2); let step1_2 = step2_1.sub(step2_2); let step1_3 = step2_0.sub(step2_3); let step1_4 = step2_4;
    let temp1 = L::rot(step2_6, step2_5, C16, -C16); let temp2 = L::rot(step2_5, step2_6, C16, C16); let step1_5 = temp1.round(); let step1_6 = temp2.round(); let step1_7 = step2_7; let step1_8 = step2_8.add(step2_11);
    let step1_9 = step2_9.add(step2_10); let step1_10 = step2_9.sub(step2_10); let step1_11 = step2_8.sub(step2_11); let step1_12 = step2_15.sub(step2_12); let step1_13 = step2_14.sub(step2_13); let step1_14 = step2_13.add(step2_14);
    let step1_15 = step2_12.add(step2_15); let step2_0 = step1_0.add(step1_7); let step2_1 = step1_1.add(step1_6); let step2_2 = step1_2.add(step1_5); let step2_3 = step1_3.add(step1_4); let step2_4 = step1_3.sub(step1_4);
    let step2_5 = step1_2.sub(step1_5); let step2_6 = step1_1.sub(step1_6); let step2_7 = step1_0.sub(step1_7); let step2_8 = step1_8; let step2_9 = step1_9; let temp1 = L::rot(step1_10, step1_13, -C16, C16);
    let temp2 = L::rot(step1_10, step1_13, C16, C16); let step2_10 = temp1.round(); let step2_13 = temp2.round(); let temp1 = L::rot(step1_11, step1_12, -C16, C16); let temp2 = L::rot(step1_11, step1_12, C16, C16); let step2_11 = temp1.round();
    let step2_12 = temp2.round(); let step2_14 = step1_14; let step2_15 = step1_15; let o_0 = step2_0.add(step2_15); let o_1 = step2_1.add(step2_14); let o_2 = step2_2.add(step2_13); let o_3 = step2_3.add(step2_12);
    let o_4 = step2_4.add(step2_11); let o_5 = step2_5.add(step2_10); let o_6 = step2_6.add(step2_9); let o_7 = step2_7.add(step2_8); let o_8 = step2_7.sub(step2_8); let o_9 = step2_6.sub(step2_9); let o_10 = step2_5.sub(step2_10);
    let o_11 = step2_4.sub(step2_11); let o_12 = step2_3.sub(step2_12); let o_13 = step2_2.sub(step2_13); let o_14 = step2_1.sub(step2_14); let o_15 = step2_0.sub(step2_15);
    [o_0, o_1, o_2, o_3, o_4, o_5, o_6, o_7, o_8, o_9, o_10, o_11, o_12, o_13, o_14, o_15]
}
#[inline(always)] fn dct32<L: Lane>(i: &[L; 32]) -> [L; 32] {
    let step1_0 = i[0]; let step1_1 = i[16]; let step1_2 = i[8]; let step1_3 = i[24]; let step1_4 = i[4]; let step1_5 = i[20]; let step1_6 = i[12]; let step1_7 = i[28]; let step1_8 = i[2]; let step1_9 = i[18]; let step1_10 = i[10];
    let step1_11 = i[26]; let step1_12 = i[6]; let step1_13 = i[22]; let step1_14 = i[14]; let step1_15 = i[30]; let temp1 = L::rot(i[1], i[31], C31, -C1); let temp2 = L::rot(i[1], i[31], C1, C31); let step1_16 = temp1.round();
    let step1_31 = temp2.round(); let temp1 = L::rot(i[17], i[15], C15, -C17); let temp2 = L::rot(i[17], i[15], C17, C15); let step1_17 = temp1.round(); let step1_30 = temp2.round(); let temp1 = L::rot(i[9], i[23], C23, -C9);
    let temp2 = L::rot(i[9], i[23], C9, C23); let step1_18 = temp1.round(); let step1_29 = temp2.round(); let temp1 = L::rot(i[25], i[7], C7, -C25); let temp2 = L::rot(i[25], i[7], C25, C7); let step1_19 = temp1.round();
    let step1_28 = temp2.round(); let temp1 = L::rot(i[5], i[27], C27, -C5); let temp2 = L::rot(i[5], i[27], C5, C27); let step1_20 = temp1.round(); let step1_27 = temp2.round(); let temp1 = L::rot(i[21], i[11], C11, -C21);
    let temp2 = L::rot(i[21], i[11], C21, C11); let step1_21 = temp1.round(); let step1_26 = temp2.round(); let temp1 = L::rot(i[13], i[19], C19, -C13); let temp2 = L::rot(i[13], i[19], C13, C19); let step1_22 = temp1.round();
    let step1_25 = temp2.round(); let temp1 = L::rot(i[29], i[3], C3, -C29); let temp2 = L::rot(i[29], i[3], C29, C3); let step1_23 = temp1.round(); let step1_24 = temp2.round(); let step2_0 = step1_0; let step2_1 = step1_1;
    let step2_2 = step1_2; let step2_3 = step1_3; let step2_4 = step1_4; let step2_5 = step1_5; let step2_6 = step1_6; let step2_7 = step1_7; let temp1 = L::rot(step1_8, step1_15, C30, -C2); let temp2 = L::rot(step1_8, step1_15, C2, C30);
    let step2_8 = temp1.round(); let step2_15 = temp2.round(); let temp1 = L::rot(step1_9, step1_14, C14, -C18); let temp2 = L::rot(step1_9, step1_14, C18, C14); let step2_9 = temp1.round(); let step2_14 = temp2.round();
    let temp1 = L::rot(step1_10, step1_13, C22, -C10); let temp2 = L::rot(step1_10, step1_13, C10, C22); let step2_10 = temp1.round(); let step2_13 = temp2.round(); let temp1 = L::rot(step1_11, step1_12, C6, -C26);
    let temp2 = L::rot(step1_11, step1_12, C26, C6); let step2_11 = temp1.round(); let step2_12 = temp2.round(); let step2_16 = step1_16.add(step1_17); let step2_17 = step1_16.sub(step1_17); let step2_18 = step1_19.sub(step1_18);
    let step2_19 = step1_18.add(step1_19); let step2_20 = step1_20.add(step1_21); let step2_21 = step1_20.sub(step1_21); let step2_22 = step1_23.sub(step1_22); let step2_23 = step1_22.add(step1_23); let step2_24 = step1_24.add(step1_25);
    let step2_25 = step1_24.sub(step1_25); let step2_26 = step1_27.sub(step1_26); let step2_27 = step1_26.add(step1_27); let step2_28 = step1_28.add(step1_29); let step2_29 = step1_28.sub(step1_29); let step2_30 = step1_31.sub(step1_30);
    let step2_31 = step1_30.add(step1_31); let step1_0 = step2_0; let step1_1 = step2_1; let step1_2 = step2_2; let step1_3 = step2_3; let temp1 = L::rot(step2_4, step2_7, C28, -C4); let temp2 = L::rot(step2_4, step2_7, C4, C28);
    let step1_4 = temp1.round(); let step1_7 = temp2.round(); let temp1 = L::rot(step2_5, step2_6, C12, -C20); let temp2 = L::rot(step2_5, step2_6, C20, C12); let step1_5 = temp1.round(); let step1_6 = temp2.round();
    let step1_8 = step2_8.add(step2_9); let step1_9 = step2_8.sub(step2_9); let step1_10 = step2_11.sub(step2_10); let step1_11 = step2_10.add(step2_11); let step1_12 = step2_12.add(step2_13); let step1_13 = step2_12.sub(step2_13);
    let step1_14 = step2_15.sub(step2_14); let step1_15 = step2_14.add(step2_15); let step1_16 = step2_16; let step1_31 = step2_31; let temp1 = L::rot(step2_17, step2_30, -C4, C28); let temp2 = L::rot(step2_17, step2_30, C28, C4);
    let step1_17 = temp1.round(); let step1_30 = temp2.round(); let temp1 = L::rot(step2_18, step2_29, -C28, -C4); let temp2 = L::rot(step2_18, step2_29, -C4, C28); let step1_18 = temp1.round(); let step1_29 = temp2.round();
    let step1_19 = step2_19; let step1_20 = step2_20; let temp1 = L::rot(step2_21, step2_26, -C20, C12); let temp2 = L::rot(step2_21, step2_26, C12, C20); let step1_21 = temp1.round(); let step1_26 = temp2.round();
    let temp1 = L::rot(step2_22, step2_25, -C12, -C20); let temp2 = L::rot(step2_22, step2_25, -C20, C12); let step1_22 = temp1.round(); let step1_25 = temp2.round(); let step1_23 = step2_23; let step1_24 = step2_24; let step1_27 = step2_27;
    let step1_28 = step2_28; let temp1 = L::rot(step1_0, step1_1, C16, C16); let temp2 = L::rot(step1_0, step1_1, C16, -C16); let step2_0 = temp1.round(); let step2_1 = temp2.round(); let temp1 = L::rot(step1_2, step1_3, C24, -C8);
    let temp2 = L::rot(step1_2, step1_3, C8, C24); let step2_2 = temp1.round(); let step2_3 = temp2.round(); let step2_4 = step1_4.add(step1_5); let step2_5 = step1_4.sub(step1_5); let step2_6 = step1_7.sub(step1_6);
    let step2_7 = step1_6.add(step1_7); let step2_8 = step1_8; let step2_15 = step1_15; let temp1 = L::rot(step1_9, step1_14, -C8, C24); let temp2 = L::rot(step1_9, step1_14, C24, C8); let step2_9 = temp1.round(); let step2_14 = temp2.round();
    let temp1 = L::rot(step1_10, step1_13, -C24, -C8); let temp2 = L::rot(step1_10, step1_13, -C8, C24); let step2_10 = temp1.round(); let step2_13 = temp2.round(); let step2_11 = step1_11; let step2_12 = step1_12;
    let step2_16 = step1_16.add(step1_19); let step2_17 = step1_17.add(step1_18); let step2_18 = step1_17.sub(step1_18); let step2_19 = step1_16.sub(step1_19); let step2_20 = step1_23.sub(step1_20); let step2_21 = step1_22.sub(step1_21);
    let step2_22 = step1_21.add(step1_22); let step2_23 = step1_20.add(step1_23); let step2_24 = step1_24.add(step1_27); let step2_25 = step1_25.add(step1_26); let step2_26 = step1_25.sub(step1_26); let step2_27 = step1_24.sub(step1_27);
    let step2_28 = step1_31.sub(step1_28); let step2_29 = step1_30.sub(step1_29); let step2_30 = step1_29.add(step1_30); let step2_31 = step1_28.add(step1_31); let step1_0 = step2_0.add(step2_3); let step1_1 = step2_1.add(step2_2);
    let step1_2 = step2_1.sub(step2_2); let step1_3 = step2_0.sub(step2_3); let step1_4 = step2_4; let temp1 = L::rot(step2_6, step2_5, C16, -C16); let temp2 = L::rot(step2_5, step2_6, C16, C16); let step1_5 = temp1.round();
    let step1_6 = temp2.round(); let step1_7 = step2_7; let step1_8 = step2_8.add(step2_11); let step1_9 = step2_9.add(step2_10); let step1_10 = step2_9.sub(step2_10); let step1_11 = step2_8.sub(step2_11); let step1_12 = step2_15.sub(step2_12);
    let step1_13 = step2_14.sub(step2_13); let step1_14 = step2_13.add(step2_14); let step1_15 = step2_12.add(step2_15); let step1_16 = step2_16; let step1_17 = step2_17; let temp1 = L::rot(step2_18, step2_29, -C8, C24);
    let temp2 = L::rot(step2_18, step2_29, C24, C8); let step1_18 = temp1.round(); let step1_29 = temp2.round(); let temp1 = L::rot(step2_19, step2_28, -C8, C24); let temp2 = L::rot(step2_19, step2_28, C24, C8); let step1_19 = temp1.round();
    let step1_28 = temp2.round(); let temp1 = L::rot(step2_20, step2_27, -C24, -C8); let temp2 = L::rot(step2_20, step2_27, -C8, C24); let step1_20 = temp1.round(); let step1_27 = temp2.round(); let temp1 = L::rot(step2_21, step2_26, -C24, -C8);
    let temp2 = L::rot(step2_21, step2_26, -C8, C24); let step1_21 = temp1.round(); let step1_26 = temp2.round(); let step1_22 = step2_22; let step1_23 = step2_23; let step1_24 = step2_24; let step1_25 = step2_25; let step1_30 = step2_30;
    let step1_31 = step2_31; let step2_0 = step1_0.add(step1_7); let step2_1 = step1_1.add(step1_6); let step2_2 = step1_2.add(step1_5); let step2_3 = step1_3.add(step1_4); let step2_4 = step1_3.sub(step1_4); let step2_5 = step1_2.sub(step1_5);
    let step2_6 = step1_1.sub(step1_6); let step2_7 = step1_0.sub(step1_7); let step2_8 = step1_8; let step2_9 = step1_9; let temp1 = L::rot(step1_10, step1_13, -C16, C16); let temp2 = L::rot(step1_10, step1_13, C16, C16);
    let step2_10 = temp1.round(); let step2_13 = temp2.round(); let temp1 = L::rot(step1_11, step1_12, -C16, C16); let temp2 = L::rot(step1_11, step1_12, C16, C16); let step2_11 = temp1.round(); let step2_12 = temp2.round();
    let step2_14 = step1_14; let step2_15 = step1_15; let step2_16 = step1_16.add(step1_23); let step2_17 = step1_17.add(step1_22); let step2_18 = step1_18.add(step1_21); let step2_19 = step1_19.add(step1_20);
    let step2_20 = step1_19.sub(step1_20); let step2_21 = step1_18.sub(step1_21); let step2_22 = step1_17.sub(step1_22); let step2_23 = step1_16.sub(step1_23); let step2_24 = step1_31.sub(step1_24); let step2_25 = step1_30.sub(step1_25);
    let step2_26 = step1_29.sub(step1_26); let step2_27 = step1_28.sub(step1_27); let step2_28 = step1_27.add(step1_28); let step2_29 = step1_26.add(step1_29); let step2_30 = step1_25.add(step1_30); let step2_31 = step1_24.add(step1_31);
    let step1_0 = step2_0.add(step2_15); let step1_1 = step2_1.add(step2_14); let step1_2 = step2_2.add(step2_13); let step1_3 = step2_3.add(step2_12); let step1_4 = step2_4.add(step2_11); let step1_5 = step2_5.add(step2_10);
    let step1_6 = step2_6.add(step2_9); let step1_7 = step2_7.add(step2_8); let step1_8 = step2_7.sub(step2_8); let step1_9 = step2_6.sub(step2_9); let step1_10 = step2_5.sub(step2_10); let step1_11 = step2_4.sub(step2_11);
    let step1_12 = step2_3.sub(step2_12); let step1_13 = step2_2.sub(step2_13); let step1_14 = step2_1.sub(step2_14); let step1_15 = step2_0.sub(step2_15); let step1_16 = step2_16; let step1_17 = step2_17; let step1_18 = step2_18;
    let step1_19 = step2_19; let temp1 = L::rot(step2_20, step2_27, -C16, C16); let temp2 = L::rot(step2_20, step2_27, C16, C16); let step1_20 = temp1.round(); let step1_27 = temp2.round(); let temp1 = L::rot(step2_21, step2_26, -C16, C16);
    let temp2 = L::rot(step2_21, step2_26, C16, C16); let step1_21 = temp1.round(); let step1_26 = temp2.round(); let temp1 = L::rot(step2_22, step2_25, -C16, C16); let temp2 = L::rot(step2_22, step2_25, C16, C16); let step1_22 = temp1.round();
    let step1_25 = temp2.round(); let temp1 = L::rot(step2_23, step2_24, -C16, C16); let temp2 = L::rot(step2_23, step2_24, C16, C16); let step1_23 = temp1.round(); let step1_24 = temp2.round(); let step1_28 = step2_28; let step1_29 = step2_29;
    let step1_30 = step2_30; let step1_31 = step2_31; let o_0 = step1_0.add(step1_31); let o_1 = step1_1.add(step1_30); let o_2 = step1_2.add(step1_29); let o_3 = step1_3.add(step1_28); let o_4 = step1_4.add(step1_27);
    let o_5 = step1_5.add(step1_26); let o_6 = step1_6.add(step1_25); let o_7 = step1_7.add(step1_24); let o_8 = step1_8.add(step1_23); let o_9 = step1_9.add(step1_22); let o_10 = step1_10.add(step1_21); let o_11 = step1_11.add(step1_20);
    let o_12 = step1_12.add(step1_19); let o_13 = step1_13.add(step1_18); let o_14 = step1_14.add(step1_17); let o_15 = step1_15.add(step1_16); let o_16 = step1_15.sub(step1_16); let o_17 = step1_14.sub(step1_17);
    let o_18 = step1_13.sub(step1_18); let o_19 = step1_12.sub(step1_19); let o_20 = step1_11.sub(step1_20); let o_21 = step1_10.sub(step1_21); let o_22 = step1_9.sub(step1_22); let o_23 = step1_8.sub(step1_23); let o_24 = step1_7.sub(step1_24);
    let o_25 = step1_6.sub(step1_25); let o_26 = step1_5.sub(step1_26); let o_27 = step1_4.sub(step1_27); let o_28 = step1_3.sub(step1_28); let o_29 = step1_2.sub(step1_29); let o_30 = step1_1.sub(step1_30); let o_31 = step1_0.sub(step1_31);
    [o_0, o_1, o_2, o_3, o_4, o_5, o_6, o_7, o_8, o_9, o_10, o_11, o_12, o_13, o_14, o_15, o_16, o_17, o_18, o_19, o_20, o_21, o_22, o_23, o_24, o_25, o_26, o_27, o_28, o_29, o_30, o_31]
}
#[inline(always)] fn sin8<L: Lane>(i: &[L; 8]) -> [L; 8] {
    let x0 = i[7]; let x1 = i[0]; let x2 = i[5]; let x3 = i[2]; let x4 = i[3]; let x5 = i[4]; let x6 = i[1]; let x7 = i[6]; let s0 = L::rot(x0, x1, C2, C30); let s1 = L::rot(x0, x1, C30, -C2); let s2 = L::rot(x2, x3, C10, C22);
    let s3 = L::rot(x2, x3, C22, -C10); let s4 = L::rot(x4, x5, C18, C14); let s5 = L::rot(x4, x5, C14, -C18); let s6 = L::rot(x6, x7, C26, C6); let s7 = L::rot(x6, x7, C6, -C26); let x0 = s0.add(s4).round(); let x1 = s1.add(s5).round();
    let x2 = s2.add(s6).round(); let x3 = s3.add(s7).round(); let x4 = s0.sub(s4).round(); let x5 = s1.sub(s5).round(); let x6 = s2.sub(s6).round(); let x7 = s3.sub(s7).round(); let s0 = x0; let s1 = x1; let s2 = x2; let s3 = x3;
    let s4 = L::rot(x4, x5, C8, C24); let s5 = L::rot(x4, x5, C24, -C8); let s6 = L::rot(x6, x7, -C24, C8); let s7 = L::rot(x6, x7, C8, C24); let x0 = s0.add(s2); let x1 = s1.add(s3); let x2 = s0.sub(s2); let x3 = s1.sub(s3);
    let x4 = s4.add(s6).round(); let x5 = s5.add(s7).round(); let x6 = s4.sub(s6).round(); let x7 = s5.sub(s7).round(); let s2 = L::rot(x2, x3, C16, C16); let s3 = L::rot(x2, x3, C16, -C16); let s6 = L::rot(x6, x7, C16, C16);
    let s7 = L::rot(x6, x7, C16, -C16); let x2 = s2.round(); let x3 = s3.round(); let x6 = s6.round(); let x7 = s7.round(); let o_0 = x0; let o_1 = x4.neg(); let o_2 = x6; let o_3 = x2.neg(); let o_4 = x3; let o_5 = x7.neg(); let o_6 = x5;
    let o_7 = x1.neg();
    [o_0, o_1, o_2, o_3, o_4, o_5, o_6, o_7]
}
#[inline(always)] fn sin16<L: Lane>(i: &[L; 16]) -> [L; 16] {
    let x0 = i[15]; let x1 = i[0]; let x2 = i[13]; let x3 = i[2]; let x4 = i[11]; let x5 = i[4]; let x6 = i[9]; let x7 = i[6]; let x8 = i[7]; let x9 = i[8]; let x10 = i[5]; let x11 = i[10]; let x12 = i[3]; let x13 = i[12]; let x14 = i[1];
    let x15 = i[14]; let s0 = L::rot(x0, x1, C1, C31); let s1 = L::rot(x0, x1, C31, -C1); let s2 = L::rot(x2, x3, C5, C27); let s3 = L::rot(x2, x3, C27, -C5); let s4 = L::rot(x4, x5, C9, C23); let s5 = L::rot(x4, x5, C23, -C9);
    let s6 = L::rot(x6, x7, C13, C19); let s7 = L::rot(x6, x7, C19, -C13); let s8 = L::rot(x8, x9, C17, C15); let s9 = L::rot(x8, x9, C15, -C17); let s10 = L::rot(x10, x11, C21, C11); let s11 = L::rot(x10, x11, C11, -C21);
    let s12 = L::rot(x12, x13, C25, C7); let s13 = L::rot(x12, x13, C7, -C25); let s14 = L::rot(x14, x15, C29, C3); let s15 = L::rot(x14, x15, C3, -C29); let x0 = s0.add(s8).round(); let x1 = s1.add(s9).round(); let x2 = s2.add(s10).round();
    let x3 = s3.add(s11).round(); let x4 = s4.add(s12).round(); let x5 = s5.add(s13).round(); let x6 = s6.add(s14).round(); let x7 = s7.add(s15).round(); let x8 = s0.sub(s8).round(); let x9 = s1.sub(s9).round(); let x10 = s2.sub(s10).round();
    let x11 = s3.sub(s11).round(); let x12 = s4.sub(s12).round(); let x13 = s5.sub(s13).round(); let x14 = s6.sub(s14).round(); let x15 = s7.sub(s15).round(); let s0 = x0; let s1 = x1; let s2 = x2; let s3 = x3; let s4 = x4; let s5 = x5;
    let s6 = x6; let s7 = x7; let s8 = L::rot(x8, x9, C4, C28); let s9 = L::rot(x8, x9, C28, -C4); let s10 = L::rot(x10, x11, C20, C12); let s11 = L::rot(x10, x11, C12, -C20); let s12 = L::rot(x12, x13, -C28, C4);
    let s13 = L::rot(x12, x13, C4, C28); let s14 = L::rot(x14, x15, -C12, C20); let s15 = L::rot(x14, x15, C20, C12); let x0 = s0.add(s4); let x1 = s1.add(s5); let x2 = s2.add(s6); let x3 = s3.add(s7); let x4 = s0.sub(s4); let x5 = s1.sub(s5);
    let x6 = s2.sub(s6); let x7 = s3.sub(s7); let x8 = s8.add(s12).round(); let x9 = s9.add(s13).round(); let x10 = s10.add(s14).round(); let x11 = s11.add(s15).round(); let x12 = s8.sub(s12).round(); let x13 = s9.sub(s13).round();
    let x14 = s10.sub(s14).round(); let x15 = s11.sub(s15).round(); let s0 = x0; let s1 = x1; let s2 = x2; let s3 = x3; let s4 = L::rot(x4, x5, C8, C24); let s5 = L::rot(x4, x5, C24, -C8); let s6 = L::rot(x6, x7, -C24, C8);
    let s7 = L::rot(x6, x7, C8, C24); let s8 = x8; let s9 = x9; let s10 = x10; let s11 = x11; let s12 = L::rot(x12, x13, C8, C24); let s13 = L::rot(x12, x13, C24, -C8); let s14 = L::rot(x14, x15, -C24, C8); let s15 = L::rot(x14, x15, C8, C24);
    let x0 = s0.add(s2); let x1 = s1.add(s3); let x2 = s0.sub(s2); let x3 = s1.sub(s3); let x4 = s4.add(s6).round(); let x5 = s5.add(s7).round(); let x6 = s4.sub(s6).round(); let x7 = s5.sub(s7).round(); let x8 = s8.add(s10);
    let x9 = s9.add(s11); let x10 = s8.sub(s10); let x11 = s9.sub(s11); let x12 = s12.add(s14).round(); let x13 = s13.add(s15).round(); let x14 = s12.sub(s14).round(); let x15 = s13.sub(s15).round(); let s2 = L::rot(x2, x3, -C16, -C16);
    let s3 = L::rot(x2, x3, C16, -C16); let s6 = L::rot(x6, x7, C16, C16); let s7 = L::rot(x6, x7, -C16, C16); let s10 = L::rot(x10, x11, C16, C16); let s11 = L::rot(x10, x11, -C16, C16); let s14 = L::rot(x14, x15, -C16, -C16);
    let s15 = L::rot(x14, x15, C16, -C16); let x2 = s2.round(); let x3 = s3.round(); let x6 = s6.round(); let x7 = s7.round(); let x10 = s10.round(); let x11 = s11.round(); let x14 = s14.round(); let x15 = s15.round(); let o_0 = x0;
    let o_1 = x8.neg(); let o_2 = x12; let o_3 = x4.neg(); let o_4 = x6; let o_5 = x14; let o_6 = x10; let o_7 = x2; let o_8 = x3; let o_9 = x11; let o_10 = x15; let o_11 = x7; let o_12 = x5; let o_13 = x13.neg(); let o_14 = x9;
    let o_15 = x1.neg();
    [o_0, o_1, o_2, o_3, o_4, o_5, o_6, o_7, o_8, o_9, o_10, o_11, o_12, o_13, o_14, o_15]
}
#[inline(always)] fn sin4<L: Lane>(i: &[L; 4]) -> [L; 4] {
    const S: [i16; 5] = [0, 5283, 9929, 13377, 15212];
    let a = L::rot(i[0], i[2], S[1], S[4]).add(L::rot(i[3], L::ZERO, S[2], 0));
    let b = L::rot(i[0], i[2], S[2], -S[1]).sub(L::rot(i[3], L::ZERO, S[4], 0));
    let c = L::rot(i[1], L::ZERO, S[3], 0);
    let d = L::rot(i[0].sub(i[2]).add(i[3]), L::ZERO, S[3], 0);
    [a.add(c).round(), b.add(c).round(), d.round(), a.add(b).sub(c).round()]
}
/// Lines, then columns. Only the first `K` of both have something in them.
#[inline(always)] fn both<L: Lane, const N: usize, const K: usize>(c: &[i16], d: &mut [u8], st: usize, by: i32, lines: impl Fn(&[L; N]) -> [L; N], cols: impl Fn(&[L; N]) -> [L; N]) {
    let mut t = [0i16; 1032];
    for g in (0..K).step_by(8) {
        let o = lines(&from_fn(|j| if j < K { L::load(&c[j * N + g..]) } else { L::ZERO }));
        for j in (0..N).step_by(8) { let f = L::flip(from_fn(|k| if j + k < N { o[j + k] } else { L::ZERO })); for (k, v) in f.into_iter().enumerate().take(N) { v.store(&mut t[(g + k) * N + j..]); } }
    }
    for g in (0..N).step_by(8) {
        let o = cols(&from_fn(|j| if j < K { L::load(&t[j * N + g..]) } else { L::ZERO }));
        for (k, v) in o.into_iter().enumerate() { v.onto(&mut d[k * st + g..], N.min(8), by); }
    }
}
/// Add what `c` says to a block of 4 << t samples. It holds column after column; `n` of its numbers were in the stream. `way`: 1 and 2 stand for the other kind of waves, downwards and across.
pub fn add<L: Lane>(c: &mut [i16], t: usize, way: usize, n: usize, d: &mut [u8], st: usize) {
    let (k, by) = (4 << t, [4, 5, 6, 6][t]);
    if n == 1 && way == 0 {
        // the same for every sample
        let r = |v: i32| v * C16 as i32 + 8192 >> 14;
        let v = L::load(&[r(r(c[0] as i32)) as i16; 8]);
        c[0] = 0;
        for y in 0..k { for x in (0..k).step_by(8) { v.onto(&mut d[y * st + x..], k.min(8), by); } }
        return;
    }
    match (t, way) {
        (0, 0) => both::<L, 4, 4>(c, d, st, by, dct4, dct4), (0, 1) => both::<L, 4, 4>(c, d, st, by, dct4, sin4), (0, 2) => both::<L, 4, 4>(c, d, st, by, sin4, dct4), (0, _) => both::<L, 4, 4>(c, d, st, by, sin4, sin4),
        (1, 0) => both::<L, 8, 8>(c, d, st, by, dct8, dct8), (1, 1) => both::<L, 8, 8>(c, d, st, by, dct8, sin8), (1, 2) => both::<L, 8, 8>(c, d, st, by, sin8, dct8), (1, _) => both::<L, 8, 8>(c, d, st, by, sin8, sin8),
        (2, 0) if n <= 38 => both::<L, 16, 8>(c, d, st, by, dct16, dct16),
        (2, 0) => both::<L, 16, 16>(c, d, st, by, dct16, dct16), (2, 1) => both::<L, 16, 16>(c, d, st, by, dct16, sin16), (2, 2) => both::<L, 16, 16>(c, d, st, by, sin16, dct16), (2, _) => both::<L, 16, 16>(c, d, st, by, sin16, sin16),
        _ if n <= 34 => both::<L, 32, 8>(c, d, st, by, dct32, dct32),
        _ if n <= 135 => both::<L, 32, 16>(c, d, st, by, dct32, dct32),
        _ => both::<L, 32, 32>(c, d, st, by, dct32, dct32),
    }
    c[..k * k].fill(0);
}
/// The one that loses nothing
pub fn exact(c: &mut [i16], d: &mut [u8], st: usize) {
    let f = |[a, c, d, b]: [i32; 4]| { let (a, d) = (a + c, d - b); let e = a - d >> 1; let (b, c) = (e - b, e - c); [a - b, b, c, d + c] };
    let t: [[i32; 4]; 4] = from_fn(|y| f(from_fn(|x| c[x * 4 + y] as i32 >> 2)));
    for x in 0..4 { for (y, v) in f(from_fn(|y| t[y][x])).into_iter().enumerate() { let p = &mut d[y * st + x]; *p = (*p as i32 + v).clamp(0, 255) as u8; } }
    c[..16].fill(0);
}
