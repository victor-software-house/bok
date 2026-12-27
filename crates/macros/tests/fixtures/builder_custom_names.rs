#[derive(Builder)]
#[bok(
    builder(
        builder_name = "CustomMaker",
        state_mod = "custom_state",
        start_fn = "start",
        finish_fn = "finish",
        setter_prefix = "set_",
        getter_prefix = "read_",
        getter,
        no_to_builder,
        crate = my_bok,
        vis = pub(crate)
    ),
    with(prefix = "set_"),
    getter(mut)
)]
struct Service {
    #[bok(builder(rename = "kind", no_setter_prefix))]
    r#type: String,
    #[bok(overwritable, builder(vis = pub, getter(no_prefix)))]
    port: u16,
}
