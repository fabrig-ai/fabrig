use super::*;
use crate::settings::{CatalogueModel, ModelSource};

const OWN_NUMBER: u32 = 64;
const STOCK_NUMBER: u32 = 9;
const OWN: Setting = Setting::Model(OWN_NUMBER);
const STOCK: Setting = Setting::Model(STOCK_NUMBER);

fn held_values() -> PreviewValues {
    let mut model = crate::Model::hole();
    model.name = b"held-model".as_slice().into();
    let stock = CatalogueModel {
        number: STOCK_NUMBER,
        model,
        source: ModelSource::Stock,
        picker: true,
        first_read: None,
        description: None,
        shown: None,
        withdrawn: false,
        estimated: false,
    };
    let mut own = stock.clone();
    own.number = OWN_NUMBER;
    own.source = ModelSource::Person;
    let mut values = PreviewValues::configured_charters(&[], &[], None);
    values.left_out.raise(1);
    values.left_out.insert(STOCK, Default { value: Value::Model(Box::new(stock)), revision: 1 }).unwrap();
    values.changes.insert(OWN, Changed { value: Some(Value::Model(Box::new(own))), revision: 1 }).unwrap();
    values
}

#[test]
fn a_completed_preview_offers_stock_instead_of_the_holder() {
    let values = held_values();
    let completed = [Item { setting: OWN, edit: Edit::Removed }, Item { setting: STOCK, edit: Edit::Reset }];
    for (items, offered, number) in [([].as_slice(), OWN, OWN_NUMBER), (completed.as_slice(), STOCK, STOCK_NUMBER)] {
        let preview = values.preview();
        assert_eq!(preview.offered(items).as_slice(), &[offered]);
        assert_eq!(catalogue::overlay_values(preview, false, items)[0].number, number);
    }
}
