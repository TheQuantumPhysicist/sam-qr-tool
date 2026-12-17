use super::*;
use rstest::rstest;
use strum::IntoEnumIterator;

#[test]
fn shapes_are_deterministic() {
    for (x, y) in [(3, 5), (0, 0), (20, 21)] {
        assert_eq!(Body::Mosaic.tile(x, y), Body::Mosaic.tile(x, y));
    }
    // The scatter swaps roughly a fifth of a 10x10 sample to dots.
    let dotted = (0..10)
        .flat_map(|x| (0..10).map(move |y| (x, y)))
        .filter(|(x, y)| Body::Mosaic.tile(*x, *y).contains("a0.36"))
        .count();
    assert!((5..=35).contains(&dotted), "mosaic dotted {dotted}");
    assert!(Body::Stripes.tile(1, 0).contains('a') && !Body::Stripes.tile(0, 0).contains('a'));
    assert!(
        Body::StripesVertical.tile(0, 1).contains('a')
            && !Body::StripesVertical.tile(0, 0).contains('a')
    );
    // Every pattern keeps every module drawn.
    for body in Body::iter() {
        assert!(!body.tile(4, 9).is_empty());
    }
}

#[rstest]
#[case(Body::Square)]
#[case(Body::Dot)]
#[case(Body::Circle)]
#[case(Body::Rounded)]
#[case(Body::Diamond)]
#[case(Body::Star)]
#[case(Body::Leaf)]
#[case(Body::Mosaic)]
#[case(Body::Stripes)]
#[case(Body::StripesVertical)]
fn tiles_are_unit_paths(#[case] body: Body) {
    let tile = body.tile(2, 3);
    assert!(tile.starts_with('M') && tile.len() > 10);
}

#[rstest]
#[case(Frame::Square)]
#[case(Frame::Rounded)]
#[case(Frame::Circle)]
#[case(Frame::Diamond)]
fn rings_punch_a_hole(#[case] frame: Frame) {
    let ring = frame.ring(0, 0);
    assert!(ring.contains('M') && ring.matches('M').count() == 2);
}

#[rstest]
#[case(Ball::Square)]
#[case(Ball::Dot)]
#[case(Ball::Rounded)]
#[case(Ball::Diamond)]
fn cores_are_bounded(#[case] ball: Ball) {
    assert!(ball.core(0, 0).starts_with('M'));
}

#[test]
fn logo_bounds() {
    let logo = Logo {
        data: "data:image/png;base64,AAAA".into(),
        fraction: 0.2,
        mode: LogoMode::Excavate,
        bubble: Bubble::None,
    };
    assert_eq!(logo.box_on(100), (40.0, 40.0, 20.0));
    assert!(valid_logo(&logo.data).is_ok());
    assert!(valid_logo("http://x/y.png").is_err());
    assert!(valid_logo("data:image/png;base64,\"x").is_err());
    assert!(valid_logo(&"data:image/png;base64,".repeat(80_000)).is_err());
}

#[test]
fn bubble_plates() {
    // Square and rounded plates pad the logo box; the circle covers its corners.
    assert!(Bubble::None.plate(10.0, 10.0, 20.0).is_none());
    let square = Bubble::Square.plate(10.0, 10.0, 20.0).unwrap();
    assert!(square.contains(r##"<rect x="8.5" y="8.5" width="23" height="23""##));
    assert!(!square.contains("rx"));
    assert!(
        Bubble::Rounded
            .plate(10.0, 10.0, 20.0)
            .unwrap()
            .contains("rx")
    );
    let circle = Bubble::Circle.plate(10.0, 10.0, 20.0).unwrap();
    assert!(circle.contains(r##"<circle cx="20" cy="20" r="15.7""##));
    // Every plate paints white so the logo stays readable on any paper.
    for bubble in [Bubble::Square, Bubble::Rounded, Bubble::Circle] {
        assert!(
            bubble
                .plate(0.0, 0.0, 10.0)
                .unwrap()
                .contains(r##"fill="#ffffff""##)
        );
    }
}

#[test]
fn bubble_names_round_trip() {
    for bubble in [
        Bubble::None,
        Bubble::Square,
        Bubble::Rounded,
        Bubble::Circle,
    ] {
        assert_eq!(bubble.as_ref().parse::<Bubble>(), Ok(bubble));
    }
    assert!("Water".parse::<Bubble>().is_err());
}

#[test]
fn paint_names_round_trip() {
    for body in Body::iter() {
        assert_eq!(body.as_ref().parse::<Body>().unwrap(), body);
    }
    assert_eq!(
        "Stripes vertical".parse::<Body>().unwrap(),
        Body::StripesVertical
    );
    assert!("".parse::<Body>().is_err());
}
