use ajar_core::blur::blur;

fn picture(width: usize, height: usize, at: impl Fn(usize, usize) -> [u8; 3]) -> Vec<u8> {
    (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).flat_map(|(x, y)| [at(x, y)[0], at(x, y)[1], at(x, y)[2], 0]).collect()
}
fn pixel(p: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
    p[(y * width + x) * 4..][..4].try_into().unwrap()
}

#[test]
fn one_colour_stays_itself_up_to_the_edges_and_turns_opaque() {
    let mut p = picture(40, 30, |_, _| [200, 60, 7]);
    blur(&mut p, 40, 30, 7);
    assert!(p.chunks(4).all(|c| c == [200, 60, 7, 255]));
}

#[test]
fn a_hard_edge_becomes_a_slope_and_far_away_nothing_changes() {
    let mut p = picture(100, 20, |x, _| if x < 50 { [0, 0, 240] } else { [240, 0, 0] });
    blur(&mut p, 100, 20, 7);
    assert_eq!(pixel(&p, 100, 5, 10), [0, 0, 240, 255]);
    assert_eq!(pixel(&p, 100, 95, 10), [240, 0, 0, 255]);
    let row: Vec<u8> = (0..100).map(|x| pixel(&p, 100, x, 10)[0]).collect();
    assert!(row.windows(2).all(|w| w[0] <= w[1]), "it only ever rises: {row:?}");
    assert!((100..=140).contains(&row[50]) && row[42] > 10 && row[58] < 230, "{row:?}");
}

#[test]
fn it_goes_down_as_well_as_across() {
    let mut p = picture(20, 100, |_, y| if y < 50 { [0; 3] } else { [240; 3] });
    blur(&mut p, 20, 100, 7);
    assert!((100..=140).contains(&pixel(&p, 20, 10, 50)[1]));
}

#[test]
fn small_and_empty_pictures_are_no_trouble() {
    blur(&mut [], 0, 0, 7);
    let mut p = picture(1, 3, |_, y| [y as u8 * 100; 3]);
    blur(&mut p, 1, 3, 7);
    assert!(p.chunks(4).all(|c| c[3] == 255));
    let mut same = picture(3, 3, |x, _| [x as u8; 3]);
    blur(&mut same, 3, 3, 0);
    assert_eq!(pixel(&same, 3, 2, 1), [2, 2, 2, 255]);
}
