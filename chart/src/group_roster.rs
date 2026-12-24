//! The roster with the islands written by our group

use harmeetsingh_broker::Broker;
use harmeetsingh_drydock::Drydock;
use rustdoit_lucarchive_island2::IslaDeMuerta;
use rustdoit_majheaale_huss::Huss;
use rustdoit_majheaale_pu::Pu;
use rustdoit_tommasocattelan_granny::Granny;
use rustdoit_tommasocattelan_mother_in_law::MotherInLaw;
use rustodit_lucarchive_island1::MesianoIsland;

use crate::roster::{IslandBuilder, Roster, boxed};

/// The islands our Chart places in a game.
#[derive(Debug, Clone, Copy, Default)]
pub struct GroupRoster;

impl Roster for GroupRoster {
    fn builders() -> Vec<IslandBuilder> {
        vec![
            boxed::<Granny>,
            boxed::<MotherInLaw>,
            boxed::<Huss>,
            boxed::<Pu>,
            boxed::<IslaDeMuerta>,
            boxed::<MesianoIsland>,
            boxed::<Broker>,
            boxed::<Drydock>,
        ]
    }
}
