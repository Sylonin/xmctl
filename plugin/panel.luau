--!nonstrict
-- Panel: connection status, battery, noise control, Speak-to-Chat and codec.
--
-- Controls are optimistic. A click stores the wanted value in `pending`, which
-- the controls show at once. The entry stays until the state stream reports the
-- value (or, after the command exited 0, any newer state) or the command fails,
-- in which case the control reverts to the stream's value and the error shows.

local xmctl = require("./lib/xmctl.luau")

local LOW_BATTERY = 15
-- After a command succeeded, how long to wait for the stream to confirm it.
local DONE_GRACE_MS = 3000
local ERROR_SHOWN_MS = 10000
-- A glyph per tone, so the state does not depend on how a theme colours the roles.
local TONE_COLORS = { ok = "primary", warn = "tertiary", error = "error", muted = "on_surface_variant" }
local TONE_GLYPHS = { ok = "circle-check", warn = "alert-triangle", error = "alert-circle", muted = "circle-dashed" }
local MODES = { "nc", "ambient", "off" }

local snapshot = xmctl.snapshot()
local pending = {}
local sequence = 0
local draftLevel = nil
local errorText = nil
local errorAtMs = 0
local isOpen = false
local showClose = true
local renderedStatus = nil

local render

local READ = {
	mode = function(state)
		return state.noise and state.noise.mode
	end,
	ambient_level = function(state)
		return state.noise and state.noise.ambient_level
	end,
	auto_ambient = function(state)
		return state.noise and state.noise.auto_ambient
	end,
	focus_on_voice = function(state)
		return state.noise and state.noise.focus_on_voice
	end,
	speak_to_chat = function(state)
		return state.speak_to_chat
	end,
}

local function effective(key, state)
	local entry = pending[key]
	if entry ~= nil then
		return entry.value
	end
	return READ[key](state)
end

local function reconcile()
	local state = snapshot and snapshot.state
	for key, entry in pending do
		if entry.doneAt ~= nil or (state ~= nil and READ[key](state) == entry.value) then
			pending[key] = nil
		end
	end
end

-- Shows a failure inline; it toasts only if the panel was closed meanwhile.
local function showError(text)
	errorText = text
	errorAtMs = noctalia.nowMs()
	if not isOpen then
		xmctl.notify(text)
	end
end

local function send(key, args, value)
	sequence += 1
	local mine = sequence
	pending[key] = { value = value, seq = mine }
	render()
	xmctl.run(args, { quiet = true }, function(ok, text)
		local entry = pending[key]
		-- A newer click on the same control owns the entry now.
		local current = entry ~= nil and entry.seq == mine
		if ok then
			if current then
				entry.doneAt = noctalia.nowMs()
			end
		else
			if current then
				pending[key] = nil
			end
			showError(text)
		end
		render()
	end)
end

-- The daemon answers at once, so the state stream shows the change without a pending entry.
local function setDisabled(disabled)
	xmctl.run({ if disabled then "disable" else "enable" }, { quiet = true }, function(ok, text)
		if not ok then
			showError(text)
			render()
		end
	end)
end

local function onMode(value)
	local state = snapshot and snapshot.state
	if state == nil or value == effective("mode", state) then
		return
	end
	send("mode", { "set", "noise", value }, value)
end

local function onToggle(key, argument, checked)
	local on = checked == "true"
	send(key, { "set", argument, if on then "on" else "off" }, on)
end

local function onLevelChange(value)
	draftLevel = math.floor(tonumber(value) or 0)
	render()
end

-- The slider sends once, when the pointer is released.
local function onLevelEnd()
	local level = draftLevel
	draftLevel = nil
	if level == nil then
		return
	end
	send("ambient_level", { "set", "ambient-level", tostring(level) }, level)
end

local function onRefresh()
	xmctl.run({ "refresh" })
end

local function card(children)
	return ui.column({ fill = "surface_container", radius = 12, padding = 12, gap = 12 }, children)
end

local function caption(text)
	return ui.label({ text = text, fontSize = 12, color = "on_surface_variant" })
end

local function toggleRow(label, key, checked, enabled, onChange)
	return ui.row({ align = "center", gap = 12 }, {
		ui.label({ text = label, color = "on_surface", flexGrow = 1 }),
		ui.toggle({ key = key, checked = checked == true, enabled = enabled, onChange = onChange }),
	})
end

local function batteryCell(label, entry, absentText)
	local level = entry ~= nil and entry.level or nil
	local value = if level ~= nil then tostring(level) .. "%" else absentText
	local low = level ~= nil and level <= LOW_BATTERY

	local valueRow = {}
	if level ~= nil and entry.charging then
		table.insert(valueRow, ui.glyph({ name = "bolt", size = 14, color = "primary" }))
	end
	table.insert(
		valueRow,
		ui.label({
			text = value,
			fontSize = if level ~= nil then 18 else 13,
			fontWeight = if level ~= nil then "bold" else "normal",
			color = if level == nil then "on_surface_variant" elseif low then "error" else "on_surface",
		})
	)

	return ui.column({
		key = "battery-" .. label,
		flexGrow = 1,
		fill = "surface_container",
		radius = 12,
		padding = 10,
		gap = 6,
		align = "center",
	}, {
		caption(label),
		ui.row({ gap = 2, align = "center", justify = "center", height = 26 }, valueRow),
		ui.progress({
			progress = (level or 0) / 100,
			fill = if low then "error" else "primary",
			track = "surface_container_highest",
			height = 4,
			radius = 2,
			-- Keeps the card height the same for "In case" and "Unknown".
			opacity = if level ~= nil then 1 else 0,
		}),
	})
end

local function batterySection(summary)
	local state = summary.state
	local battery = state.battery
	if battery ~= nil and battery.read_at ~= nil then
		local cells = {
			batteryCell(noctalia.tr("battery.left"), battery.left, noctalia.tr("battery.in_case")),
			batteryCell(noctalia.tr("battery.right"), battery.right, noctalia.tr("battery.in_case")),
			batteryCell(noctalia.tr("battery.case"), battery["case"], noctalia.tr("battery.unknown")),
		}
		local children = { ui.row({ gap = 8 }, cells) }
		-- Over an open channel the levels are current; otherwise say how old they are.
		if summary.link ~= "open" then
			table.insert(children, caption(noctalia.tr("battery.read", { ago = xmctl.ago(battery.read_at) })))
		end
		return ui.column({ gap = 6 }, children)
	end

	local level = summary.device.bluez_battery
	if summary.connected and level ~= nil then
		return ui.column({ gap = 6 }, {
			ui.row({ gap = 8 }, {
				batteryCell(
					noctalia.tr("battery.title"),
					{ level = level, charging = false },
					noctalia.tr("battery.unknown")
				),
			}),
			caption(noctalia.tr("battery.bluetooth")),
		})
	end
	return nil
end

local function noiseSection(summary, state)
	local mode = effective("mode", state)

	-- Buttons rather than ui.segmented: a segmented control sizes its segments
	-- to their labels and leaves a gap at the end of the row.
	local buttons = {}
	for _, candidate in MODES do
		local chosen = candidate == mode
		table.insert(
			buttons,
			ui.button({
				key = "mode-" .. candidate,
				text = xmctl.modeLabel(candidate),
				variant = if chosen then "primary" else "default",
				selected = chosen,
				-- Share the row in proportion to the label, so none is cut short.
				flexGrow = math.max(0.6, #xmctl.modeLabel(candidate) / 10),
				enabled = summary.usable,
				onClick = function()
					onMode(candidate)
				end,
			})
		)
	end

	local children = {
		caption(noctalia.tr("noise.title")),
		ui.row({ gap = 6 }, buttons),
	}

	if mode == "ambient" then
		local caps = state.caps or {}
		local range = caps.ambient_level
		local auto = effective("auto_ambient", state) == true
		local rows = {}

		if caps.auto_ambient and state.noise and state.noise.auto_ambient ~= nil then
			table.insert(
				rows,
				toggleRow(noctalia.tr("ambient.auto"), "auto-ambient", auto, summary.usable, function(checked)
					onToggle("auto_ambient", "auto-ambient", checked)
				end)
			)
		end

		if range ~= nil then
			local level = draftLevel or effective("ambient_level", state) or range[1]
			local sliderEnabled = summary.usable and not auto
			table.insert(
				rows,
				ui.column({ gap = 6, opacity = if sliderEnabled then 1 else 0.5 }, {
					ui.row({ align = "center" }, {
						ui.label({ text = noctalia.tr("ambient.level"), color = "on_surface", flexGrow = 1 }),
						ui.label({ text = tostring(level), color = "on_surface_variant" }),
					}),
					ui.slider({
						key = "ambient-level",
						min = range[1],
						max = range[2],
						step = 1,
						value = level,
						enabled = sliderEnabled,
						onChange = onLevelChange,
						onDragEnd = onLevelEnd,
					}),
				})
			)
		end

		table.insert(
			rows,
			toggleRow(
				noctalia.tr("ambient.focus"),
				"focus-on-voice",
				effective("focus_on_voice", state),
				summary.usable,
				function(checked)
					onToggle("focus_on_voice", "focus-on-voice", checked)
				end
			)
		)
		table.insert(children, card(rows))
	end

	return ui.column({ gap = 8 }, children)
end

local function footer(state)
	local parts = {}
	if state.codec ~= nil then
		table.insert(parts, noctalia.tr("footer.codec") .. " " .. state.codec)
	end
	if state.firmware ~= nil then
		table.insert(parts, noctalia.tr("footer.firmware") .. " " .. state.firmware)
	end
	if #parts == 0 then
		return nil
	end
	return caption(table.concat(parts, "   "))
end

local function header(summary, statusText, tone)
	local title = noctalia.tr("title.fallback")
	if summary.state ~= nil then
		title = summary.state.model or (summary.device and summary.device.name) or title
	end

	local actions = {
		ui.button({
			glyph = "refresh",
			variant = "ghost",
			tooltip = noctalia.tr("action.refresh"),
			enabled = summary.usable,
			onClick = onRefresh,
		}),
		ui.button({
			glyph = "power",
			variant = "ghost",
			tooltip = noctalia.tr(if summary.disabled then "action.enable" else "action.disable"),
			enabled = summary.state ~= nil and summary.state.daemon ~= false,
			onClick = function()
				setDisabled(not summary.disabled)
			end,
		}),
	}
	if showClose then
		table.insert(
			actions,
			ui.button({
				glyph = "close",
				variant = "ghost",
				tooltip = noctalia.tr("action.close"),
				onClick = function()
					panel.close()
				end,
			})
		)
	end

	return ui.row({ align = "center", gap = 10 }, {
		ui.glyph({
			name = if summary.connected then "headphones-filled" else "headphones-off",
			size = 24,
			color = if summary.connected then "primary" else "on_surface_variant",
		}),
		ui.column({ flexGrow = 1, gap = 2, align = "start" }, {
			ui.label({ text = title, fontSize = 15, fontWeight = "bold", color = "on_surface" }),
			ui.row({ gap = 6, align = "center" }, {
				ui.glyph({ name = TONE_GLYPHS[tone], size = 13, color = TONE_COLORS[tone] }),
				ui.label({
					text = statusText,
					fontSize = 12,
					color = "on_surface_variant",
					maxLines = 3,
					maxWidth = 190,
				}),
			}),
		}),
		ui.row({ gap = 0, align = "center" }, actions),
	})
end

function render()
	if not isOpen then
		return
	end
	local summary = xmctl.summary(snapshot)
	local statusText, tone = xmctl.status(summary)
	renderedStatus = statusText

	local children = { header(summary, statusText, tone) }

	if errorText ~= nil and noctalia.nowMs() - errorAtMs < ERROR_SHOWN_MS then
		table.insert(
			children,
			ui.row({ gap = 8, align = "center", fill = "error/0.15", radius = 10, padding = 10 }, {
				ui.glyph({ name = "alert-circle", size = 16, color = "error" }),
				ui.label({ text = errorText, color = "on_surface", fontSize = 12, maxLines = 4, flexGrow = 1 }),
			})
		)
	end

	if summary.disabled then
		table.insert(
			children,
			card({
				caption(noctalia.tr("disabled.text")),
				ui.button({
					text = noctalia.tr("action.enable"),
					glyph = "power",
					variant = "primary",
					onClick = function()
						setDisabled(false)
					end,
				}),
			})
		)
	elseif summary.device ~= nil then
		local state = summary.state
		local battery = batterySection(summary)
		if battery ~= nil then
			table.insert(children, battery)
		end
		table.insert(children, noiseSection(summary, state))
		if state.caps ~= nil and state.caps.speak_to_chat then
			table.insert(
				children,
				card({
					toggleRow(
						noctalia.tr("speak_to_chat"),
						"speak-to-chat",
						effective("speak_to_chat", state),
						summary.usable and (effective("speak_to_chat", state) ~= nil),
						function(checked)
							onToggle("speak_to_chat", "speak-to-chat", checked)
						end
					),
				})
			)
		end
		local foot = footer(state)
		if foot ~= nil then
			table.insert(children, foot)
		end
	end

	panel.render(ui.column({ gap = 14 }, children))
end

noctalia.state.watch(xmctl.STATE_KEY, function(value)
	snapshot = value
	reconcile()
	render()
end)

-- Drops confirmed entries that the stream never echoed, expires the error line
-- and keeps the "updated N min ago" text current.
noctalia.setUpdateInterval(1000)
function update()
	if not isOpen then
		return
	end
	local now = noctalia.nowMs()
	local changed = false
	for key, entry in pending do
		if entry.doneAt ~= nil and now - entry.doneAt > DONE_GRACE_MS then
			pending[key] = nil
			changed = true
		end
	end
	if errorText ~= nil and now - errorAtMs >= ERROR_SHOWN_MS then
		errorText = nil
		changed = true
	end
	if not changed then
		local statusText = xmctl.status(xmctl.summary(snapshot))
		changed = statusText ~= renderedStatus
	end
	if changed then
		render()
	end
end

function onOpen(_context)
	isOpen = true
	errorText = nil
	draftLevel = nil
	snapshot = xmctl.snapshot()
	showClose = noctalia.getSetting("shell.show_close_buttons") ~= false
	render()

	-- Read the earbuds now so the panel shows current values. This opens the
	-- control channel, so skip it while the earbuds are away or another app has it.
	local summary = xmctl.summary(snapshot)
	if snapshot == nil or summary.usable then
		xmctl.run({ "refresh" }, { quiet = true })
	end
end

function onClose()
	isOpen = false
end
