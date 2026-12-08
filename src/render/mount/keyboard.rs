//! Keeps the focused input clear of the software keyboard, as the iOS and
//! Android backends do. The window does not move for the keyboard
//! (`KeyboardAvoidMode.NONE`): the app learns its height from the
//! environment and may make room itself. What it leaves under the keyboard
//! is revealed here once it laid out: the nearest scroll view around the
//! input scrolls as far as it can, and the content of the input's screen
//! (or modal, or the surface) moves up by what is still covered.

use nsh_core::NodeId;
use ohos_arkui_binding::{
    component::attribute::ArkUICommonAttribute, types::attribute::ArkUINodeAttributeType as A,
};

use super::Mounter;
use crate::render::node::{Node, Result};

/// Room kept between the input and the keyboard, as on iOS and Android.
const MARGIN: f32 = 12.0;

impl Mounter {
    /// Reveals the focused input above a keyboard `keyboard` points high
    /// (0 when hidden), and moves back what an earlier call moved once the
    /// keyboard hides, the input loses focus or the app made room itself.
    pub(crate) fn avoid_keyboard(&self, keyboard: f32) -> Result<()> {
        let target = if keyboard > 0.0 {
            self.reveal_focused_input(keyboard)?
        } else {
            None
        };
        let previous = self.keyboard_pan.take();
        if let Some((id, _)) = previous
            && target.is_none_or(|(container, _)| container != id)
            && let Ok(node) = self.node(id)
        {
            pan(node, 0.0)?;
        }
        let Some((container, shift)) = target else {
            return Ok(());
        };
        if previous.map_or(0.0, |(_, moved)| moved) != shift {
            pan(self.node(container)?, shift)?;
        }
        if shift > 0.0 {
            self.keyboard_pan.set(Some((container, shift)));
        }
        Ok(())
    }

    /// Scrolls the focused input's nearest scroll view to reveal it, and
    /// returns the container to move and by how much for the rest.
    fn reveal_focused_input(&self, keyboard: f32) -> Result<Option<(NodeId, f32)>> {
        let Some(input) = self.nodes.values().find(|node| {
            node.input
                .borrow()
                .as_ref()
                .is_some_and(|input| input.is_focused())
        }) else {
            return Ok(None);
        };
        // The input's bottom in its container, from the layout the app
        // committed: ArkUI may not have laid that out yet. Positions do
        // not include the container's own move.
        let frame = input.frame.get();
        let mut bottom = frame.y + frame.height;
        let mut scroll = None;
        let mut parent = input.parent_node.borrow().upgrade();
        let container = loop {
            let Some(node) = parent else {
                return Ok(None);
            };
            if node.id == nsh_core::ROOT_ID
                || node.screen.borrow().is_some()
                || node.modal.borrow().is_some()
            {
                break node;
            }
            if let Some(scroller) = node.scroll.borrow().as_ref() {
                bottom -= scroller.nsh_offset().1;
                if scroll.is_none() {
                    scroll = Some(scroller.clone());
                }
            }
            bottom += node.frame.get().y;
            parent = node.parent_node.borrow().upgrade();
        };
        let scale = self.scale.get();
        let Some(surface) = self.mount.parent.upgrade() else {
            return Ok(None);
        };
        let surface_top = surface.borrow().layout_position_in_window()?.y as f32 / scale;
        let container_top =
            container.mounted().borrow().layout_position_in_window()?.y as f32 / scale;
        let keyboard_top =
            surface_top + self.node(nsh_core::ROOT_ID)?.frame.get().height - keyboard;
        let mut covered = container_top + bottom + MARGIN - keyboard_top;
        if covered > 0.0
            && let Some(scroller) = scroll
        {
            let (_, offset) = scroller.current_offset();
            let room = scroller.current_content_size().1 - scroller.current_viewport().1 - offset;
            let by = covered.min(room);
            if by > 0.0 {
                scroller.host_scroll_by(0.0, by, true)?;
                covered -= by;
            }
        }
        Ok(Some((container.id, covered.clamp(0.0, keyboard))))
    }
}

/// Moves `node`'s content up by `shift` points.
fn pan(node: &Node, shift: f32) -> Result<()> {
    node.mounted()
        .borrow()
        .set_attribute(A::Translate, [0.0, -shift, 0.0].into())?;
    Ok(())
}
