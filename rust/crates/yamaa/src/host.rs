//! The two host ports, where a binding author looks (#3766). Beside the
//! scalar values of [`crate::scalar`], which project functions exchange,
//! they hold what a binding implements to serve the engine and every other
//! type the ports' methods take and return.

pub mod functions;
pub mod resolver;
