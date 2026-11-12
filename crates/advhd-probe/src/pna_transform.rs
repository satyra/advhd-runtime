//! A PNA child's centre is transformed about its parent's canvas pivot.
//! Native 4D36DF builds this matrix with 48AA10; 4D3766 passes it to the child.
pub(crate) fn child_offset(
    canvas: [u32; 2],
    part: [u32; 2],
    origin: [f32; 2],
    scale: [f32; 2],
    roll: f32,
) -> [f32; 2] {
    let pivot = std::array::from_fn::<_, 2, _>(|i| (canvas[i] as f32 - part[i] as f32) * 0.5);
    let [dx, dy] = [origin[0] - pivot[0], origin[1] - pivot[1]];
    let (sin, cos) = (roll * f32::from_bits(0x3c8efa35)).sin_cos();
    [
        pivot[0] + scale[0] * (cos * dx + sin * dy),
        pivot[1] + scale[1] * (-sin * dx + cos * dy),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cropped_centres_match_original_parent_matrix() {
        for line in include_str!("../../../tests/compatibility/ws2-pna-transform-evidence.txt")
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
        {
            let p: Vec<f32> = line
                .split_whitespace()
                .map(|v| v.parse().unwrap())
                .collect();
            assert_eq!(p.len(), 11);
            let offset = child_offset(
                [p[0] as u32, p[1] as u32],
                [p[2] as u32, p[3] as u32],
                [p[4], p[5]],
                [p[6], p[7]],
                p[8],
            );
            for i in 0..2 {
                assert!(
                    (offset[i] + p[2 + i] * 0.5 - p[9 + i]).abs() < 0.001,
                    "{line}: {offset:?}"
                );
            }
        }
    }
}
