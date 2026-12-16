--!nonstrict
-- Control-center tile: shows the noise mode, click cycles it, right click opens the panel.

local xmctl = require("./lib/xmctl.luau")

local function render(snapshot)
	local summary = xmctl.summary(snapshot)
	if summary.connected and summary.mode ~= nil then
		-- The tile is narrow, so it uses shorter names than the panel.
		shortcut.setLabel(noctalia.tr("shortcut.mode." .. summary.mode))
		shortcut.setIcon(xmctl.modeGlyph(summary.mode))
	else
		shortcut.setLabel(noctalia.tr("shortcut.idle"))
		shortcut.setIcon(if summary.connected then "headphones" else "headphones-off")
	end
	shortcut.setActive(summary.connected and summary.mode ~= nil and summary.mode ~= "off")
	shortcut.setEnabled(summary.usable)
end

noctalia.state.watch(xmctl.STATE_KEY, render)

function onClick()
	xmctl.run({ "set", "noise", "cycle" })
end

function onRightClick()
	noctalia.togglePanel(xmctl.PANEL_ID)
end

render(xmctl.snapshot())
