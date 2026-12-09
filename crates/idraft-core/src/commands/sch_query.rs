//! Read-only schematic queries.

use super::NoParams;
use crate::engine::{Ctx, Session, no_project};
use crate::error::CoreError;
use crate::registry::{CommandKind, Registry, TypedCommand};
use crate::schematic::connectivity::Netlist;

fn sch_get_netlist(ctx: &mut Ctx, _: NoParams) -> Result<Netlist, CoreError> {
    let Session { doc, conn, .. } = &mut *ctx.session;
    let doc = doc.as_ref().ok_or_else(no_project)?;
    Ok(conn.get(doc).netlist(doc))
}

pub(crate) fn register(r: &mut Registry) {
    r.register(TypedCommand::boxed(
        "sch_get_netlist",
        CommandKind::Query,
        "The schematic's nets (name, aliases, pins, labels) and parts (reference, value, footprint).",
        sch_get_netlist,
    ));
}
