//! Background sampler: Docker, services and project discovery run off the UI thread,
//! so a slow Docker daemon can never freeze the window.

use crate::docker::{self, DockerState};
use crate::projects::{self, Project};
use crate::services::{self, Service};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

#[derive(Clone, Default)]
pub struct Bg {
    pub docker: DockerState,
    pub services: Vec<Service>,
    pub projects: Vec<Project>,
    pub ready: bool,
}

/// `active` is true while the window is visible. When it is false the sampler sleeps.
pub fn start(active: Arc<AtomicBool>) -> Arc<Mutex<Bg>> {
    let shared = Arc::new(Mutex::new(Bg::default()));
    let out = shared.clone();
    thread::spawn(move || {
        let mut dk = docker::Sampler::new();
        let mut sv = services::Sampler::new();
        let mut tick: u64 = 0;
        loop {
            if tick == 0 || active.load(Ordering::Relaxed) {
                let d = dk.sample();
                let s = sv.sample();
                let p = if tick % 10 == 0 { Some(projects::discover()) } else { None };
                let mut g = out.lock().unwrap();
                g.docker = d;
                g.services = s;
                if let Some(p) = p {
                    g.projects = p;
                }
                g.ready = true;
            }
            tick += 1;
            thread::sleep(Duration::from_secs(3));
        }
    });
    shared
}
