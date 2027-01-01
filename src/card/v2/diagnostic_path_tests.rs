use super::*;

fn plain_text() -> Text {
    Text::plain("text")
}

fn callback() -> Behavior {
    Behavior::callback(JsonValue::from(serde_json::json!({"action": "ok"})))
}

#[test]
fn diagnostic_paths_follow_nested_columns_and_containers() {
    fn nested(set: ColumnSet) -> Box<CardValidationError> {
        let element = Element::Form(Form::new("form").element(Element::ColumnSet(
            ColumnSet::new().column(Column::new().element(Element::ColumnSet(set))),
        )));
        CardDocument::new_with_diagnostic(
            Card::new()
                .config(Config::new().update_multi())
                .body(Body::new().element(element)),
        )
        .unwrap_err()
    }

    let base = "/body/elements/0/elements/0/columns/0/elements/0";
    for (set, code, path) in [
        (
            ColumnSet::new().column(Column::new().width(ColumnWidth::Pixels("15px".into()))),
            "invalid_column_width",
            "columns/0/width",
        ),
        (
            ColumnSet::new()
                .column(Column::new())
                .column(Column::new().weight(0)),
            "invalid_column_weight",
            "columns/1/weight",
        ),
        (
            ColumnSet::new()
                .flex_mode(ColumnFlexMode::Stretch)
                .column(Column::new().width(ColumnWidth::Pixels("16px".into()))),
            "column_layout_requires_fixed_flex_mode",
            "flex_mode",
        ),
    ] {
        let failure = nested(set);
        assert_eq!(failure.error.code(), code);
        assert_eq!(failure.diagnostic.path, format!("{base}/{path}"));
    }
}

#[test]
fn diagnostic_field_mappings_are_stable_for_each_validation_family() {
    let cases = vec![
        (
            Element::Div(Div::new(plain_text())),
            ValidationError::InvalidDivWidth("bad".into()),
            "width",
        ),
        (
            Element::Img(Image::new("img", plain_text())),
            ValidationError::ImageSizeRequiresCropScale,
            "scale_type",
        ),
        (
            Element::Img(Image::new("img", plain_text())),
            ValidationError::InvalidCornerRadius("bad".into()),
            "corner_radius",
        ),
        (
            Element::ImgCombination(ImageCombination::new(ImageCombinationMode::Double)),
            ValidationError::TooManyImagesInCombination {
                mode: ImageCombinationMode::Double,
                count: 3,
            },
            "img_list",
        ),
        (
            Element::ImgCombination(ImageCombination::new(ImageCombinationMode::Double)),
            ValidationError::InvalidCornerRadius("bad".into()),
            "corner_radius",
        ),
        (
            Element::PersonList(PersonList::new()),
            ValidationError::InvalidPersonListLines,
            "lines",
        ),
        (
            Element::Chart(Chart::new(serde_json::json!({}).into())),
            ValidationError::InvalidChartSpec,
            "chart_spec",
        ),
        (
            Element::Chart(Chart::new(serde_json::json!({}).into())),
            ValidationError::InvalidChartHeight("bad".into()),
            "height",
        ),
        (
            Element::Table(Table::new()),
            ValidationError::EmptyTableColumns,
            "columns",
        ),
        (
            Element::Table(Table::new()),
            ValidationError::EmptyTableRows,
            "rows",
        ),
        (
            Element::Table(Table::new()),
            ValidationError::InvalidTablePageSize(0),
            "page_size",
        ),
        (
            Element::Table(Table::new()),
            ValidationError::InvalidTableRowHeight("bad".into()),
            "row_height",
        ),
        (
            Element::Table(Table::new()),
            ValidationError::InvalidTableRowMaxHeight("bad".into()),
            "row_max_height",
        ),
        (
            Element::Table(Table::new()),
            ValidationError::TableRowMaxHeightRequiresAutoRowHeight,
            "row_max_height",
        ),
        (
            Element::ColumnSet(ColumnSet::new()),
            ValidationError::EmptyColumnSet,
            "columns",
        ),
        (
            Element::Form(Form::new("form")),
            ValidationError::EmptyForm("form".into()),
            "elements",
        ),
        (
            Element::Form(Form::new("form")),
            ValidationError::FormNestedOutsideBody,
            "tag",
        ),
        (
            Element::InteractiveContainer(InteractiveContainer::new(callback())),
            ValidationError::EmptyInteractiveContainer,
            "elements",
        ),
        (
            Element::InteractiveContainer(InteractiveContainer::new(callback())),
            ValidationError::MissingInteractiveContainerBehavior,
            "behaviors",
        ),
        (
            Element::InteractiveContainer(InteractiveContainer::new(callback())),
            ValidationError::InvalidInteractiveContainerWidth("bad".into()),
            "width",
        ),
        (
            Element::InteractiveContainer(InteractiveContainer::new(callback())),
            ValidationError::InvalidInteractiveContainerHeight("bad".into()),
            "height",
        ),
        (
            Element::Button(Button::new(plain_text())),
            ValidationError::ButtonTextRequiresPlainText,
            "text",
        ),
        (
            Element::Button(Button::new(plain_text())),
            ValidationError::MissingButtonBehavior,
            "behaviors",
        ),
        (
            Element::Button(Button::new(plain_text())),
            ValidationError::MissingFormButtonAction,
            "form_action_type",
        ),
        (
            Element::Button(Button::new(plain_text())),
            ValidationError::ButtonBehaviorConflict,
            "behaviors",
        ),
        (
            Element::Input(Input::new("input")),
            ValidationError::InvalidInputMaxLength(0),
            "max_length",
        ),
        (
            Element::Input(Input::new("input")),
            ValidationError::InvalidControlWidth("bad".into()),
            "width",
        ),
        (
            Element::SelectImg(ImageSelect::new(vec![], callback())),
            ValidationError::MissingImageSelectBehavior,
            "behaviors",
        ),
        (
            Element::SelectImg(ImageSelect::new(vec![], callback())),
            ValidationError::ImagePreviewOutsideForm,
            "can_preview",
        ),
        (
            Element::CollapsiblePanel(CollapsiblePanel::new(CollapsiblePanelHeader::new(
                plain_text(),
            ))),
            ValidationError::InvalidCornerRadius("bad".into()),
            "border/corner_radius",
        ),
        (
            Element::Table(Table::new()),
            ValidationError::TableNestedOutsideBody,
            "tag",
        ),
        (
            Element::SelectImg(ImageSelect::new(vec![], callback())),
            ValidationError::MultiSelectImageOutsideForm,
            "multi_select",
        ),
        (
            Element::Checker(Checker::new()),
            ValidationError::TooManyCheckerButtons(4),
            "button_area/buttons",
        ),
        (
            Element::Overflow(Overflow::new()),
            ValidationError::EmptyOptions("overflow"),
            "options",
        ),
        (
            Element::DatePicker(DatePicker::new()),
            ValidationError::MissingPickerValue("date_picker"),
            "placeholder",
        ),
        (
            Element::MultiSelectStatic(MultiStaticSelect::new()),
            ValidationError::InvalidInitialOption("multi_select_static", "bad".into()),
            "selected_values",
        ),
        (
            Element::SelectStatic(StaticSelect::new()),
            ValidationError::InvalidInitialIndex(3),
            "initial_index",
        ),
        (
            Element::PickerDatetime(DatetimePicker::new()),
            ValidationError::InvalidPickerInitialValue("picker_datetime", "bad".into()),
            "initial_datetime",
        ),
        (
            Element::SelectPerson(PersonSelect::new()),
            ValidationError::DuplicateOptionValue("bad".into()),
            "options",
        ),
        (
            Element::Input(Input::new("input")),
            ValidationError::PlainTextRequired("input.placeholder"),
            "placeholder",
        ),
        (
            Element::Input(Input::new("input")),
            ValidationError::TextTooLong {
                field: "input.placeholder",
                length: 301,
            },
            "placeholder",
        ),
    ];
    for (element, error, field) in cases {
        assert_eq!(element_error_field(&element, &error), field);
    }
}
