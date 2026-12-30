use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Character,
    Vehicle,
    Trap,
    Crystal,
    Other,
}

impl Kind {
    pub fn of(id: u16) -> Self {
        match id {
            0..=32
            | 100..=115
            | 404
            | 416
            | 419
            | 430
            | 450..=485
            | 502..=543
            | 601..=631
            | 1000..=1015
            | 2000..=2015
            | 3000..=3015
            | 3400..=3428 => Self::Character,
            210..=220 => Self::Trap,
            3220..=3241 => Self::Vehicle,
            660 | 661 | 680..=689 => Self::Crystal,
            _ => Self::Other,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Character => "Character",
            Self::Vehicle => "Vehicle",
            Self::Trap => "Trap",
            Self::Crystal => "Creation crystal",
            Self::Other => "Collectible",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Identity(pub u16, pub u16);

impl Identity {
    pub fn name(self) -> Option<&'static str> {
        FIGURES.iter().find(|f| f.0 == self).map(|f| f.1)
    }
    pub fn game(self) -> &'static str {
        match self.1 >> 12 {
            0 => "Spyro’s Adventure",
            1 => "Giants",
            2 => "Swap Force",
            3 => "Trap Team",
            4 => "SuperChargers",
            5 => "Imaginators",
            _ => "Unknown series",
        }
    }
    pub fn changeable(self) -> bool {
        self.1 < 0x5000
            && !(600..700).contains(&self.0)
            && self.name().is_some()
            && Kind::of(self.0) == Kind::Character
    }
}
impl std::fmt::Display for Identity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.0, self.1)
    }
}

pub(crate) static FIGURES: LazyLock<Vec<(Identity, &str)>> = LazyLock::new(|| {
    include_str!("../data/figures.tsv")
        .lines()
        .map(|line| {
            let mut cols = line.split('\t');
            let mut number = || {
                cols.next()
                    .and_then(|s| s.parse().ok())
                    .expect("numeric figure catalog column")
            };
            (
                Identity(number(), number()),
                cols.next().expect("figure name"),
            )
        })
        .collect()
});

pub(crate) fn options(data: &'static str) -> impl Iterator<Item = (u16, &'static str)> {
    data.lines().map(|line| {
        let (id, name) = line.split_once('\t').expect("catalog separator");
        (id.parse().expect("numeric catalog ID"), name)
    })
}
pub(crate) const HATS: &str = include_str!("../data/hats.tsv");
pub(crate) const VILLAINS: &str = include_str!("../data/villains.tsv");
pub(crate) const TRINKETS: &str = include_str!("../data/trinkets.tsv");
pub(crate) const ACCESSORIES: [&str; 4] = [
    include_str!("../data/decoration.tsv"),
    include_str!("../data/topper.tsv"),
    include_str!("../data/neon.tsv"),
    include_str!("../data/shout.tsv"),
];

#[test]
fn unique_and_consistent_catalogs() {
    assert_eq!(Identity(16, 0).name(), Some("Spyro"));
    assert_eq!(Identity(621, 20480).name(), Some("Chompy Mage"));
    for pair in FIGURES.windows(2) {
        let (a, b) = (pair[0].0, pair[1].0);
        assert!((a.0, a.1) < (b.0, b.1));
    }
    for table in [VILLAINS, TRINKETS, HATS].into_iter().chain(ACCESSORIES) {
        let mut ids = std::collections::BTreeSet::new();
        for (i, name) in options(table) {
            assert!(ids.insert(i));
            assert!(!name.trim().is_empty());
        }
        assert!(ids.contains(&0));
    }
}
