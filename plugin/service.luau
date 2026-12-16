--!nonstrict
-- Runs `xmctl watch`, publishes each state line for the widget, shortcut and
-- panel, and handles the IPC events behind keybinds.
--
--   noctalia msg plugin syl/xmctl:service all cycle
--   noctalia msg plugin syl/xmctl:service all set-noise nc|ambient|off
--   noctalia msg plugin syl/xmctl:service all refresh
--   noctalia msg plugin syl/xmctl:service all enable|disable
--
-- The service defines no onConfigChanged, so a changed `command` setting makes
-- the host restart it, which also ends the old watch process.

local xmctl = require("./lib/xmctl.luau")

local RESTART_MIN_MS = 2000
local RESTART_MAX_MS = 30000
-- runStream has no exit callback. The shell line below prints this marker when
-- the watch process ends, with its exit status after the prefix.
local EXIT_PREFIX = "xmctl-plugin:exit:"
local SCHEMA = 1

local restartAt = nil
local backoffMs = RESTART_MIN_MS
-- The last line of plain text xmctl printed, kept to explain an exit.
local lastText = nil

local function publish(state, errorText)
	noctalia.state.set(xmctl.STATE_KEY, {
		state = state,
		error = errorText,
		at = noctalia.nowMs(),
	})
end

local function scheduleRestart()
	restartAt = noctalia.nowMs() + backoffMs
	backoffMs = math.min(backoffMs * 2, RESTART_MAX_MS)
end

local function onLine(line)
	if line == "" then
		return
	end

	if string.sub(line, 1, #EXIT_PREFIX) == EXIT_PREFIX then
		local code = tonumber(string.sub(line, #EXIT_PREFIX + 1))
		local reason
		if code == 127 or code == 126 then
			-- The shell could not run the command; its own message names the shell, not xmctl.
			reason = noctalia.tr("error.spawn", { command = xmctl.command() })
		else
			reason = lastText or noctalia.tr("error.exit", { code = code or "?" })
		end
		publish(nil, reason)
		scheduleRestart()
		return
	end

	local value = noctalia.json.decode(line)
	if type(value) ~= "table" or value.v == nil then
		-- Not a state line: stderr text such as "command not found".
		lastText = line
		noctalia.log("xmctl watch: " .. line)
		return
	end

	if value.v ~= SCHEMA then
		publish(nil, noctalia.tr("error.schema", { version = tostring(value.v) }))
		return
	end
	backoffMs = RESTART_MIN_MS
	publish(value, nil)
end

local function startWatch()
	restartAt = nil
	lastText = nil
	-- runStream takes a shell string, so the command is single-quoted. The
	-- trailing printf reports the exit status of the watch process.
	local quoted = "'" .. (string.gsub(xmctl.command(), "'", "'\\''")) .. "'"
	local script = quoted .. " watch 2>&1; printf '\\n" .. EXIT_PREFIX .. '%s\\n\' "$?"'
	if not noctalia.runStream(script, onLine) then
		publish(nil, noctalia.tr("error.watch"))
		scheduleRestart()
	end
end

noctalia.setUpdateInterval(1000)

function update()
	if restartAt ~= nil and noctalia.nowMs() >= restartAt then
		startWatch()
	end
end

function onIpc(event, payload)
	if event == "cycle" then
		xmctl.run({ "set", "noise", "cycle" })
	elseif event == "set-noise" then
		if payload == "nc" or payload == "ambient" or payload == "off" then
			xmctl.run({ "set", "noise", payload })
		else
			xmctl.fail(noctalia.tr("error.mode", { mode = tostring(payload) }))
		end
	elseif event == "refresh" then
		xmctl.run({ "refresh" })
	elseif event == "enable" or event == "disable" then
		xmctl.run({ event })
	else
		noctalia.log("unknown IPC event: " .. tostring(event))
	end
end

startWatch()
