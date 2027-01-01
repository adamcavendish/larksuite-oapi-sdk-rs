//! Build three Card JSON 2.0 layouts offline and print the resulting documents.

use larksuite_oapi_sdk_rs::LarkError;
use larksuite_oapi_sdk_rs::card::v2::{
    Behavior, Body, Button, ButtonType, Card, CardDocument, CollapsiblePanel,
    CollapsiblePanelHeader, ColumnSet, Config, Element, Form, FormActionType, Input, InputType,
    Markdown, MultiStaticSelect, SelectOption, StaticSelect, Text, ValidationError,
};
use serde::Serialize;

#[derive(Serialize)]
struct Action<'a> {
    action: &'a str,
}

fn action_button(label: &str, action: &str) -> Result<Button, LarkError> {
    let callback = Behavior::callback_typed(&Action { action })?;
    Ok(Button::new(Text::plain(label)).behavior(callback))
}

fn action_panel() -> Result<CardDocument, Box<dyn std::error::Error>> {
    let buttons = ColumnSet::equal_buttons([
        action_button("Accept", "accept")?.button_type(ButtonType::PrimaryFilled),
        action_button("Decline", "decline")?.button_type(ButtonType::Default),
    ]);
    let details = CollapsiblePanel::new(CollapsiblePanelHeader::new(Text::plain("Details")))
        .expanded(false)
        .element(Element::Markdown(Markdown::new("Requested **today**")));
    let body = Body::new()
        .element(Element::ColumnSet(buttons))
        .element(Element::CollapsiblePanel(details));
    Ok(CardDocument::new(
        Card::new().config(Config::new().update_multi()).body(body),
    )?)
}

fn choice_form() -> Result<CardDocument, ValidationError> {
    let rating = StaticSelect::new()
        .name("rating")
        .required(true)
        .placeholder(Text::plain("Rate this answer"))
        .initial_index(0)
        .option(SelectOption::new(Text::plain("Helpful"), "yes"))
        .option(SelectOption::new(Text::plain("Needs work"), "no"));
    let topics = MultiStaticSelect::new()
        .name("topics")
        .required(false)
        .selected_values(["details"])
        .option(SelectOption::new(Text::plain("Details"), "details"))
        .option(SelectOption::new(Text::plain("Examples"), "examples"));
    let comment = Input::new("comment")
        .required(false)
        .placeholder(Text::plain("Add context"))
        .input_type(InputType::MultilineText)
        .max_length(500);
    let submit = Button::new(Text::plain("Send"))
        .name("submit")
        .form_action(FormActionType::Submit);
    let form = Form::new("feedback")
        .element(Element::SelectStatic(rating))
        .element(Element::MultiSelectStatic(topics))
        .element(Element::Input(comment))
        .element(Element::Button(submit));
    CardDocument::new(
        Card::new()
            .config(Config::new().update_multi())
            .body(Body::new().element(Element::Form(form))),
    )
}

fn stream_controls() -> Result<CardDocument, Box<dyn std::error::Error>> {
    let answer = Markdown::new("Preparing").element_id("answer");
    let actions = ColumnSet::equal_buttons([action_button("Stop", "stop")?]).element_id("actions");
    Ok(CardDocument::new(
        Card::new()
            .config(Config::new().update_multi().streaming_mode(true))
            .body(
                Body::new()
                    .element(Element::Markdown(answer))
                    .element(Element::ColumnSet(actions)),
            ),
    )?)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    for document in [action_panel()?, choice_form()?, stream_controls()?] {
        println!("{}", serde_json::to_string_pretty(&document)?);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authored_layouts_match_the_protocol_fixtures() {
        for (document, fixture) in [
            (
                action_panel().unwrap(),
                include_str!("../tests/fixtures/card_protocol/card_json_v2/action_panel.json"),
            ),
            (
                choice_form().unwrap(),
                include_str!("../tests/fixtures/card_protocol/card_json_v2/choice_form.json"),
            ),
            (
                stream_controls().unwrap(),
                include_str!("../tests/fixtures/card_protocol/card_json_v2/stream_controls.json"),
            ),
        ] {
            let expected: serde_json::Value = serde_json::from_str(fixture).unwrap();
            assert_eq!(serde_json::to_value(document).unwrap(), expected);
        }
    }
}
