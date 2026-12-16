--!nonstrict
-- Bar widget: a glyph for the noise mode and the battery level. Left click
-- toggles the panel, right click cycles the noise mode.

local xmctl = require("./lib/xmctl.luau")

local LOW_BATTERY = 15

local snapshot = xmctl.snapshot()
local hideWhenDisconnected = noctalia.getConfig("hide_when_disconnected") ~= false

-- Glyph colour per mode; every value is a palette role.
local MODE_COLORS = {
	nc = "primary",
	ambient = "tertiary",
	off = "on_surface",
}

local function percent(level)
	return tostring(level) .. "%"
end

local function batteryRow(key, entry, state)
	local text
	if entry ~= nil and entry.level ~= nil then
		text = percent(entry.level)
		if entry.charging then
			text = text .. " (" .. noctalia.tr("battery.charging") .. ")"
		end
	elseif key ~= "case" and state.battery.read_at ~= nil then
		text = noctalia.tr("battery.in_case")
	else
		return nil
	end
	return { key = noctalia.tr("battery." .. key), value = text }
end

local function tooltipRows(summary)
	local rows = {}
	local state = summary.state
	local status = xmctl.status(summary)
	if state == nil or not summary.connected then
		table.insert(rows, { key = noctalia.tr("tooltip.status"), value = status })
		return rows
	end

	table.insert(rows, {
		key = noctalia.tr("tooltip.model"),
		value = state.model or summary.device.name or noctalia.tr("title.fallback"),
	})

	local battery = state.battery
	local anyLevel = false
	if battery ~= nil and battery.read_at ~= nil then
		for _, key in { "left", "right", "case" } do
			local row = batteryRow(key, battery[key], state)
			if row ~= nil then
				anyLevel = true
				table.insert(rows, row)
			end
		end
		if anyLevel then
			table.insert(rows, {
				key = noctalia.tr("tooltip.battery"),
				value = noctalia.tr("battery.read", { ago = xmctl.ago(battery.read_at) }),
			})
		end
	end
	if not anyLevel and summary.device.bluez_battery ~= nil then
		table.insert(rows, { key = noctalia.tr("tooltip.battery"), value = percent(summary.device.bluez_battery) })
	end

	if summary.mode ~= nil and not summary.disabled then
		table.insert(rows, { key = noctalia.tr("tooltip.noise"), value = xmctl.modeLabel(summary.mode) })
	end
	table.insert(rows, { key = noctalia.tr("tooltip.status"), value = status })
	return rows
end

local function render()
	local summary = xmctl.summary(snapshot)

	if hideWhenDisconnected and not summary.connected then
		barWidget.setVisible(false)
		return
	end
	barWidget.setVisible(true)
	barWidget.setTooltip(tooltipRows(summary))

	if not summary.connected then
		barWidget.setGlyph("headphones-off")
		barWidget.setGlyphColor("on_surface_variant")
		barWidget.setText("")
		return
	end

	if summary.disabled then
		-- The cached mode may be stale while xmctl is turned off.
		barWidget.setGlyph("headphones")
		barWidget.setGlyphColor("on_surface_variant")
	else
		barWidget.setGlyph(xmctl.modeGlyph(summary.mode))
		barWidget.setGlyphColor(MODE_COLORS[summary.mode] or "on_surface")
	end

	local level = xmctl.barLevel(summary)
	if level == nil then
		barWidget.setText("")
	else
		-- A vertical bar has no room for the percent sign.
		barWidget.setText(if barWidget.isVertical() then tostring(level) else percent(level))
		barWidget.setColor(if level <= LOW_BATTERY then "error" else "on_surface")
	end
end

noctalia.state.watch(xmctl.STATE_KEY, function(value)
	snapshot = value
	render()
end)

-- The tooltip says how long ago the levels were read, so refresh it now and then.
noctalia.setUpdateInterval(30000)
function update()
	render()
end

function onConfigChanged()
	hideWhenDisconnected = noctalia.getConfig("hide_when_disconnected") ~= false
	render()
end

function onClick()
	noctalia.togglePanel(xmctl.PANEL_ID)
end

function onRightClick()
	xmctl.run({ "set", "noise", "cycle" })
end

render()
