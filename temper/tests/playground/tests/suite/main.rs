mod driver;
mod set_up;
mod tui;
mod walk;
mod world;

// A reconnect publishes Running before the ordinary read of .temper returns.
fn wait_for_home_ways(page: &mut temper_client_walk_world::web::Page, within: skein_lib::Duration) {
    use temper_engine_domain_forge::PlaygroundState;
    use temper_playground::programs::Process;
    page.until(page.now().saturating_add(within), |page| {
        let Process::Service(service) = &page.world().processes()[0] else { return Ok(None) };
        let Some(engine) = service.service.engine_domain() else { return Ok(None) };
        let project =
            engine.playground().filter(|row| row.state == PlaygroundState::Running).and_then(|row| row.project);
        let ready =
            project.and_then(|project| engine.forge().temper_revision(project)).is_some_and(|row| row.commit.is_some());
        Ok(ready.then_some(()))
    })
    .expect("the connected repository's ways have been read");
}
