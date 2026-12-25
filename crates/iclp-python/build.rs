// SPDX-License-Identifier: GPL-2.0-or-later
//! On macOS, says that Python itself will provide Python's functions when it
//! loads the library.

fn main() {
    pyo3_build_config::add_extension_module_link_args();
}
