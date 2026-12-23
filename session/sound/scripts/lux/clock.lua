-- Lux: hands the chosen buffer size and sample rate to PipeWire, which forgets
-- them when it stops. See wireplumber.conf.d/50-lux.conf.

local KEYS = {
  ["lux.buffer-size"] = "clock.force-quantum",
  ["lux.sample-rate"] = "clock.force-rate",
}

pipewire_settings = ObjectManager {
  Interest {
    type = "metadata",
    Constraint { "metadata.name", "=", "settings" },
  }
}

local function apply (setting)
  local metadata = pipewire_settings:lookup ()
  if metadata then
    metadata:set (0, KEYS[setting], "", tostring (Settings.get_int (setting)))
  end
end

pipewire_settings:connect ("object-added", function ()
  for setting in pairs (KEYS) do
    -- PipeWire starts with 0, no choice.
    if Settings.get_int (setting) ~= 0 then
      apply (setting)
    end
  end
end)

for setting in pairs (KEYS) do
  Settings.subscribe (setting, function () apply (setting) end)
end

pipewire_settings:activate ()
