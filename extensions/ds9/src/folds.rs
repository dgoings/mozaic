use mozaic_wit_json::Event;
use serde::{Deserialize, Serialize};

use crate::mozaic_ds9::{CurrentOfferReply, Fold, Offer, SandboxOffered, Upcasters};

#[derive(Default, Serialize, Deserialize)]
pub struct Ds9 {
    offer: Option<Offer>,
}

impl Fold for Ds9 {
    fn sandbox_offered(&mut self, event: Event<SandboxOffered>) -> Result<(), String> {
        let SandboxOffered { sandbox, cloud } = event.payload;
        self.offer = Some(Offer { sandbox, cloud });
        Ok(())
    }

    fn current_offer(&self) -> CurrentOfferReply {
        self.offer.clone()
    }
}

impl Upcasters for Ds9 {}
