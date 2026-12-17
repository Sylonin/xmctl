--!nonstrict
-- Helpers shared by every entry. Each entry loads its own copy of this module,
-- so it keeps no state of its own.

local M = {}

-- The service publishes { state = <xmctl state object>?, error = string?, at = ms }
-- under this key. `state` is nil until the first line arrives and while xmctl
-- watch is down; `error` then says why.
M.STATE_KEY = "snapshot"
M.PANEL_ID = "syl/xmctl:panel"

local MODE_GLYPHS = {
	nc = "headphones-filled",
	ambient = "ear",
	off = "headphones",
}

-- The code in the contract is "nc"; the label is what the earbuds' own app calls it.
function M.modeLabel(mode)
	if mode == "nc" or mode == "ambient" or mode == "off" then
		return noctalia.tr("noise.mode." .. mode)
	end
	return noctalia.tr("noise.unknown")
end

function M.modeGlyph(mode)
	return MODE_GLYPHS[mode] or "headphones"
end

function M.command()
	local command = noctalia.getConfig("command")
	if type(command) ~= "string" then
		return "xmctl"
	end
	command = noctalia.string.trim(command)
	if command == "" then
		return "xmctl"
	end
	return command
end

function M.snapshot()
	return noctalia.state.get(M.STATE_KEY)
end

-- Distils the snapshot into what the widget, shortcut and panel all ask for.
function M.summary(snapshot)
	local state = snapshot and snapshot.state
	local device = state and state.device
	local connected = device ~= nil and device.connected == true
	local link = state and state.link or "closed"
	-- Turned off with `xmctl disable`: the daemon refuses to open the channel.
	local disabled = state ~= nil and state.disabled == true
	return {
		snapshot = snapshot,
		state = state,
		device = device,
		connected = connected,
		link = link,
		disabled = disabled,
		-- A busy channel belongs to another app and commands would only fail; an
		-- opening one is still being set up.
		usable = connected and not disabled and link ~= "busy" and link ~= "opening",
		mode = state and state.noise and state.noise.mode,
	}
end

function M.ago(unixSeconds)
	local seconds = math.max(0, math.floor(noctalia.nowMs() / 1000) - unixSeconds)
	if seconds < 60 then
		return noctalia.tr("time.just_now")
	end
	local minutes = seconds // 60
	if minutes < 60 then
		return noctalia.tr("time.minutes_ago", { count = minutes })
	end
	local hours = minutes // 60
	if hours < 48 then
		return noctalia.tr("time.hours_ago", { count = hours })
	end
	return noctalia.tr("time.days_ago", { count = hours // 24 })
end

-- One line saying whether the earbuds can be controlled, and a tone for it:
-- "ok", "warn", "error" or "muted".
function M.status(summary)
	local snapshot = summary.snapshot
	if snapshot == nil then
		return noctalia.tr("status.waiting"), "muted"
	end
	local state = summary.state
	if state == nil then
		return noctalia.tr("status.unavailable", { reason = snapshot.error or "?" }), "error"
	end
	if state.daemon == false then
		return noctalia.tr("status.no_daemon"), "error"
	end
	if summary.disabled then
		return noctalia.tr("status.disabled"), "muted"
	end
	if summary.device == nil then
		return noctalia.tr("status.no_device"), "muted"
	end
	if not summary.connected then
		return noctalia.tr("status.disconnected"), "muted"
	end
	local link = summary.link
	if link == "open" then
		return noctalia.tr("status.open"), "ok"
	elseif link == "opening" then
		return noctalia.tr("status.opening"), "warn"
	elseif link == "busy" then
		return noctalia.tr("status.busy"), "warn"
	elseif link == "failed" then
		return noctalia.tr("status.failed", { error = state.link_error or "?" }), "error"
	end
	-- The earbuds closed the channel or moved it to a transport xmctl lacks. Not an error.
	if state.link_note ~= nil then
		return noctalia.tr("status.closed_note", { note = state.link_note }), "muted"
	end
	if state.synced_at ~= nil then
		return noctalia.tr("status.closed_updated", { ago = M.ago(state.synced_at) }), "muted"
	end
	return noctalia.tr("status.closed"), "muted"
end

-- The level the bar shows: the lower earbud while the channel is open, otherwise
-- the single level BlueZ reports, which stays current with the channel closed.
function M.barLevel(summary)
	local state = summary.state
	if state == nil then
		return nil
	end
	if summary.link == "open" and state.battery ~= nil then
		local lowest: number? = nil
		for _, side in { "left", "right" } do
			local entry = state.battery[side]
			local level = entry and entry.level
			if type(level) == "number" and (lowest == nil or level < lowest) then
				lowest = level
			end
		end
		if lowest ~= nil then
			return lowest
		end
	end
	return summary.device and summary.device.bluez_battery
end

local function errorText(result, command)
	local text = noctalia.string.trim(result.stderr or "")
	if text ~= "" then
		return string.sub(text, 1, 300)
	end
	if result.timedOut then
		return noctalia.tr("error.timeout")
	end
	-- The shell convention for "could not exec"; xmctl itself exits 1 or 2.
	if result.exitCode == 127 or result.exitCode == 126 then
		return noctalia.tr("error.spawn", { command = command })
	end
	return noctalia.tr("error.exit", { code = result.exitCode })
end

function M.notify(text)
	noctalia.notifyError(noctalia.tr("error.title"), text)
end

function M.fail(text)
	noctalia.log("xmctl: " .. text)
	M.notify(text)
end

-- Runs `<command> <args...>` as an argv, so no value is ever parsed by a shell.
-- A failure is shown as a toast unless opts.quiet is set. onDone(ok, errorText)
-- is called once either way. opts.timeoutMs defaults to 20 s: with the control
-- channel closed, a command waits for the Bluetooth connect and handshake
-- first, which takes up to about 15 s.
function M.run(args, opts, onDone)
	opts = opts or {}
	local argv = { M.command() }
	for _, arg in args do
		table.insert(argv, arg)
	end

	local function finish(ok, text)
		if not ok then
			if opts.quiet then
				noctalia.log("xmctl: " .. text)
			else
				M.fail(text)
			end
		end
		if onDone ~= nil then
			onDone(ok, text)
		end
	end

	local accepted = noctalia.runAsync(argv, function(result)
		if result.exitCode == 0 and not result.timedOut then
			finish(true, nil)
		else
			finish(false, errorText(result, argv[1]))
		end
	end, opts.timeoutMs or 20000)

	if not accepted then
		finish(false, noctalia.tr("error.spawn", { command = argv[1] }))
	end
end

return M
