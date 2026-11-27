fn main() {
    // The app binary's link settings (Swift's rpath, deployment target), as Prism apps need.
    prism_build::link_app();
}
