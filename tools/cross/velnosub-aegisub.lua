-- velnosub Faz 5 (P5.1/P5.2) — aegisub.* gerçek yüzeyi: LuaJIT FFI ile
-- libvelnosub-abi.so üzerinden (UI ile AYNI kol; dialog ABI P4.5 III).
-- Veri yolu: dosya ABI'da açılır, satır okunur/yazılır, makro koşar,
-- kayıt edilir, ikinci tutamacta kalıcılık teyit edilir.
-- Koşullar: LD_LIBRARY_PATH abi .so'yu çözümlemeli; VELNOSUB_CONFIG_JSON
-- (varsayılan default_config.json); koşumlarda çıktı "> dosya".
-- İmaretler (print ile, C++ [AUL] log'undan ayrık): [AUS1] dosya açıldı,
-- [AUS2] makro koştu, [AUS3] yazıldı, [AUS4] kalıcılık, [AUS5] pump tamam.

local ffi = require("ffi")
local context = aegisub.__mobile_context or {}
aegisub.__mobile_context = nil

local function parent_dir(path)
	return path and path:match("^(.*)[/\\][^/\\]+$") or nil
end

local script_dir = parent_dir(context.script)
local user_modules = os.getenv("VELNOSUB_MODULE_DIR")
if script_dir then
	package.path = script_dir .. "/?.lua;" .. script_dir .. "/?/init.lua;" .. package.path
end
if user_modules then
	-- LuaJIT native modules use the platform's own library format.
	-- Do not try to load Android/Linux shared objects on Windows.
	local suffix = ffi.os == "Windows" and ".dll" or ".so"
	package.cpath = user_modules .. "/?" .. suffix .. ";"
		.. user_modules .. "/lib?" .. suffix .. ";" .. package.cpath
end

ffi.cdef[[
int velnosub_abi_init(const char *config_json_path);
int velnosub_abi_open(const char *in_path);
int velnosub_abi_event_count(int h);
int velnosub_abi_style_count(int h);
int velnosub_abi_style_of(int h, int idx, char *buf, int buflen);
int velnosub_abi_line_text(int h, int idx, char *buf, int buflen);
int velnosub_abi_line_times(int h, int idx, char *buf, int buflen);
int velnosub_abi_line_meta(int h, int idx, char *buf, int buflen);
int velnosub_abi_line_insert(int h, int idx, const char *metin, const char *bas, const char *son, const char *stil);
int velnosub_abi_line_delete(int h, int idx);
int velnosub_abi_edit_line(int h, int idx, const char *text);
int velnosub_abi_save(int h, const char *out_path);
int velnosub_abi_close(int h);
const char *velnosub_abi_last_error();
int velnosub_abi_dialog_open(const char *spec);
int velnosub_abi_dialog_count(int h);
int velnosub_abi_dialog_btncount(int h);
int velnosub_abi_dialog_ctl(int h, int idx, char *buf, int buflen);
int velnosub_abi_dialog_button(int h, int idx, char *buf, int buflen);
int velnosub_abi_dialog_set(int h, int idx, const char *deger);
int velnosub_abi_dialog_show(int h, int dugme);
int velnosub_abi_dialog_showid(int h);
int velnosub_abi_dialog_close(int h);
int velnosub_abi_line_meta_set(int h, int idx, const char *style, const char *actor, const char *effect,
                               int comment, int layer);
int velnosub_abi_line_margins(int h, int idx, int left, int right, int vertical);
int velnosub_abi_style_add(int h, const char *name);
int velnosub_abi_style_write(int h, int idx, const char *data);
int velnosub_abi_move_last_style(int h, int position);
int velnosub_abi_line_times_set(int h, int idx, long long ms_bas, long long ms_son);
int velnosub_abi_text_extents(const char *yol_font, double boyut,
                              int kalin, int italik, double harf_bos,
                              double olcek_x, double olcek_y,
                              const char *metin, double *out4);
]]

local abi = ffi.load("velnosub-abi")

local function hatasi(nerede)
	local e = ffi.string(abi.velnosub_abi_last_error())
	return nerede .. ": " .. (e == "" and "bilinmeyen hata" or e)
end

-- satır dizgesi okuma kuralı: rc<0 hata; rc<n-1 tamam; değilse tampon büyüt
local function oku(fn, h, idx)
	local n = 512
	while true do
		local b = ffi.new("char[?]", n)
		local rc = fn(h, idx, b, n)
		if rc < 0 then
			return nil, hatasi("oku")
		end
		if rc < n - 1 then
			return ffi.string(b, rc)
		end
		n = n * 2
	end
end

local hata_ayikla do
	local haneler = {}
	function hata_ayikla(s)
		haneler = {}
		for h in (s .. "|"):gmatch("(.-)|") do
			haneler[#haneler + 1] = h
		end
		return haneler
	end
end

-- LuaJIT (5.1) math.tointeger'sız: tam sayı kontrolü elle
local function tam_sayi(v)
	local n = tonumber(v)
	if not n or n % 1 ~= 0 or n ~= n then
		return nil
	end
	return n
end

-- ---- satır tablosu: text + start_time/end_time ----------------------
-- P5.2 dilim: zamanlar artık upstream auto4 biçiminde MS TAMSAYISI'dır
-- (eski dizge P5.1 sınırıydı): okuma ASS dizgesinden ayrışır, yazımsı
-- line_times_set ABI'sine ms olarak gider.
-- ASS zaman dizgesi → ms ("0:00:01.23", negatif "-0:00:01.23")
local function zaman_ms(z)
	local neg, h, m, s, cc =
		tostring(z):match("^%s*(-?)(%d+):(%d+):(%d+)%.(%d+)%s*$")
	if not h then return nil end
	local ms = (tonumber(h) * 3600 + tonumber(m) * 60 + tonumber(s)) * 1000
		+ tonumber(cc:sub(1, 2)) * 10
	if neg == "-" then ms = -ms end
	return ms
end
-- ms → ASS zaman dizgesi ("h:mm:ss.cc"; negatif öneki "-")
local function ms_zaman(ms)
	if type(ms) ~= "number" then return tostring(ms) end
	local v = math.floor(math.abs(ms) + 0.5)
	local cc = v % 100
	local t = math.floor(v / 100)
	local s = t % 60
	local m = math.floor(t / 60) % 60
	local h = math.floor(t / 3600)
	return ("%s%d:%02d:%02d.%02d")
		:format(ms < 0 and "-" or "", h, m, s, cc)
end
local function satir_oku(h, i0)
	local metin, e1 = oku(abi.velnosub_abi_line_text, h, i0)
	if not metin then error(e1, 2) end
	local zaman, e2 = oku(abi.velnosub_abi_line_times, h, i0)
	if not zaman then error(e2, 2) end
	local bas, son = zaman:match("^(.*) / (.*)$")
	if not bas then
		bas, son = zaman, zaman
	end
	local ms_bas = zaman_ms(bas)
	local ms_son = zaman_ms(son)
	if not ms_bas or not ms_son then
		error(("zaman dizgesi ASS biçiminde değil: %s"):format(zaman), 2)
	end
	-- P5.3: aegisub satır alanları — class (ABI olay kolunda hep
	-- "dialogue") + comment (Comment olayı bayrağı)
	local meta = oku(abi.velnosub_abi_line_meta, h, i0)
	if not meta then error(hatasi("line_meta"), 2) end
	local mhaneler = hata_ayikla(meta)
	-- P5 dilim 4: karaskel hattı alanları — upstream LuaDialogueToLua
	-- kardeşliği; margin_b tek slot (upstream t=b, Margin[2])
	return {
		text = metin,
		start_time = ms_bas,
		end_time = ms_son,
		class = mhaneler[1] or "dialogue",
		comment = mhaneler[2] == "1",
		layer = tonumber(mhaneler[3] or 0) or 0,
		style = mhaneler[4] or "",
		actor = mhaneler[5] or "",
		effect = mhaneler[6] or "",
		margin_l = tonumber(mhaneler[7] or 0) or 0,
		margin_r = tonumber(mhaneler[8] or 0) or 0,
		margin_t = tonumber(mhaneler[9] or 0) or 0,
		margin_b = tonumber(mhaneler[9] or 0) or 0,
	}
end

-- ---- P5 dilim V: upstream satır uzayı ---------------------------------
-- Upstream LuaAssFile lines = [Script Info] + Styles + Events sırası;
-- Info satırları ABI'da yoktur, dosyadan AssParser::ParseScriptInfoLine
-- kuralı bire bir taranır: ';' satırı, "Collisions:", ':' taşmayan,
-- 19 işçi öznitelik ve "Automation Settings " öneki Info'ya DÖNÜŞMEZ;
-- boş satır kayım değiştirmez; bölüm başlığı durumu çevirir.

local function bilgi_satirlari(yol)
	local ozl = {
		["Automation Scripts"] = 1, ["Export Filters"] = 1,
		["Export Encoding"] = 1, ["Last Style Storage"] = 1,
		["Audio URI"] = 1, ["Audio File"] = 1, ["Video File"] = 1,
		["Timecodes File"] = 1, ["Keyframes File"] = 1,
		["Video Zoom Percent"] = 1, ["Scroll Position"] = 1,
		["Active Line"] = 1, ["Video Position"] = 1,
		["Video AR Mode"] = 1, ["Video AR Value"] = 1,
		["Aegisub Video Zoom Percent"] = 1,
		["Aegisub Scroll Position"] = 1,
		["Aegisub Active Line"] = 1,
		["Aegisub Video Position"] = 1,
	}
	local liste = {}
	if not yol then return liste end
	local ff = io.open(tostring(yol), "rb")
	if not ff then return liste end
	local durum = "info" -- upstream kurucu başlangıç durumu
	for satir in ff:lines() do
		satir = (satir:gsub("\r$", ""))
		if satir == "" then
			-- upstream data.empty(): kayım değişmez
		elseif satir:sub(1, 1) == "[" and satir:sub(-1) == "]" then
			durum = ((satir:lower()) == "[script info]") and "info" or "diger"
		elseif durum == "info" then
			if satir:sub(1, 1) ~= ";" and satir:sub(1, 11) ~= "Collisions:" then
				local pos = satir:find(":", 1, true)
				if pos then
					local key = satir:sub(1, pos - 1)
					if ozl[key] then
						-- işçi öznitelik: Info girişine dönüşmez
					elseif key:sub(1, 20) == "Automation Settings " then
						-- otomasyon ayarı: Info girişine dönüşmez
					else
						liste[#liste + 1] = {
							key = key,
							value = (satir:sub(pos + 1):gsub("^%s+", "")),
							raw = satir,
						}
					end
				end
			end
		end
	end
	ff:close()
	return liste
end

-- ---- P5 dilim V+1: ABI stil 13-kanal dizgesi → auto4 stiller tablosu
-- Upstream auto4_lua_assfile.cpp AssEntryToLua style dalıyla aynı alan
-- kümesi: fontname ('font' değil), renkler GetAssStyleFormatted+'&',
-- margin_t/b aynı marj slotu, relative_to=2, class="style".
local function stil_nesne(h, i0)
	local dizge, e = oku(abi.velnosub_abi_style_of, h, i0)
	if not dizge then error(e, 3) end
	local hucre = {}
	local bas = 1
	while true do
		local _, son = dizge:find("|", bas, true)
		if not son then
			hucre[#hucre + 1] = dizge:sub(bas)
			break
		end
		hucre[#hucre + 1] = dizge:sub(bas, son - 1)
		bas = son + 1
	end
	if #hucre ~= 13 then
		error(("stil dizgesi 13 kanal değil: %d (%s)")
		      :format(#hucre, dizge:sub(1, 40)), 3)
	end
	local b, it, un, st = hucre[8]:match("^(%d),(%d),(%d),(%d)$")
	if not b then error("bayrak kanalı bozuk: " .. hucre[8], 3) end
	local ml, mr, mv = hucre[10]:match("^(%d+),(%d+),(%d+)$")
	if not ml then error("marj kanalı bozuk: " .. hucre[10], 3) end
	local sx, sy, sp, ag = hucre[12]:match("^(.-),(.-),(.-),(.+)$")
	if not sx then error("ölçek kanalı bozuk: " .. hucre[12], 3) end
	local bs, ow, sw = hucre[13]:match("^(%d+),(.-),(.-)$")
	if not bs then error("kenar kanalı bozuk: " .. hucre[13], 3) end
	local on = function(v) return tonumber(v) or 0 end
	return {
		class = "style",
		name = hucre[1],
		fontname = hucre[2],
		fontsize = on(hucre[3]),
		color1 = hucre[4] .. "&",
		color2 = hucre[5] .. "&",
		color3 = hucre[6] .. "&",
		color4 = hucre[7] .. "&",
		bold = b == "1",
		italic = it == "1",
		underline = un == "1",
		strikeout = st == "1",
		scale_x = on(sx), scale_y = on(sy),
		spacing = on(sp), angle = on(ag),
		borderstyle = on(bs), outline = on(ow), shadow = on(sw),
		align = on(hucre[9]),
		margin_l = on(ml), margin_r = on(mr),
		margin_t = on(mv), margin_b = on(mv),
		encoding = on(hucre[11]),
		relative_to = 2,
	}
end

-- ---- P5 dilim 1: subs.styles okuma proxy'si ---------------------------
-- karaskel.collect_head yaklaşımı: styles.n / styles[i] / styles[name];
-- okuma kesilmiş, birebir ABI stil kanallarından her seferinde taze
local function stiller_nesne(h)
	local adede = function()
		local n = abi.velnosub_abi_style_count(h)
		if n < 0 then error(hatasi("style_count"), 3) end
		return n
	end
	local proxy = newproxy(true)
	local mt = getmetatable(proxy)
	mt.__index = function(_, i)
		if type(i) == "number" then
			local n = adede()
			if i < 1 or i > n or i % 1 ~= 0 then return nil end
			return stil_nesne(h, i - 1)
		elseif type(i) == "string" then
			if i == "n" then return adede() end
			-- ad araması: tanım sırası, ilk eşleşme (upstream iequals
			-- karışımı: Lua karaskel katmanı eşitlik arar) 
			local n = adede()
			for k = 0, n - 1 do
				local st = stil_nesne(h, k)
				if st.name == i then return st end
			end
			return nil
		end
		return nil
	end
	mt.__len = function() return adede() end
	mt.__ipairs = function()
		local i = 0
		return function()
			local n = adede()
			i = i + 1
			if i > n then return nil end
			return i, stil_nesne(h, i - 1)
		end
	end
	return proxy
end

-- ---- P5 dilim 2: script_resolution ------------------------------------
-- upstream AssFile::GetResolution kardeşliği: Info listesinden
-- PlayResX/Y (iequals → ilk eşleşme; atoi baştan-tam-sayı; boş/bulunmaz 0
-- -- Gabest tam kuralları: 0,0→384x288; x=0→y==1024?1280:y*4/3; y=0→
-- x==1280?1024:x*3/4 (int bölme kırpımlı)
local function atoi_bas(v)
	local n = tonumber(tostring(v):match("^%s*(-?%d+)"))
	return n or 0
end
local function cozunurluk_oku(bilgi)
	local px, py = 0, 0
	for _, b in ipairs(bilgi) do
		local k = b.key:lower()
		if k == "playresx" then
			px = atoi_bas(b.value)
		elseif k == "playresy" then
			py = atoi_bas(b.value)
		end
	end
	if px == 0 and py == 0 then
		px, py = 384, 288
	elseif px == 0 then
		px = (py == 1024) and 1280 or math.floor(py * 4 / 3)
	elseif py == 0 then
		py = (px == 1280) and 1024 or math.floor(px * 3 / 4)
	end
	return px, py
end

-- LuaJIT builds without 5.2 compatibility ignore __ipairs on userdata.
local native_ipairs = ipairs
function ipairs(value)
	if type(value) == "userdata" then
		local meta = getmetatable(value)
		if type(meta) == "table" and meta.__ipairs then
			return meta.__ipairs(value)
		end
	end
	return native_ipairs(value)
end

local function set_dialogue_fields(h, index, line)
	local comment = line.comment == nil and -1 or (line.comment and 1 or 0)
	if abi.velnosub_abi_line_meta_set(h, index, line.style, line.actor, line.effect,
	    comment, tonumber(line.layer) or -1) ~= 0 then
		error(hatasi("line_meta_set"), 2)
	end
	if abi.velnosub_abi_line_margins(h, index, tonumber(line.margin_l) or -1,
	    tonumber(line.margin_r) or -1, tonumber(line.margin_t or line.margin_b) or -1) ~= 0 then
		error(hatasi("line_margins"), 2)
	end
end

local function write_style(h, index, line)
	local function flag(value) return value and 1 or 0 end
	local function color(value) return tostring(value):gsub("&$", "") end
	local name, font = tostring(line.name), tostring(line.fontname)
	if name:find("|", 1, true) or font:find("|", 1, true) then error("stil adı geçersiz", 2) end
	local fields = {name, font, line.fontsize,
		color(line.color1), color(line.color2), color(line.color3), color(line.color4),
		table.concat({flag(line.bold), flag(line.italic), flag(line.underline), flag(line.strikeout)}, ","),
		line.align, table.concat({line.margin_l, line.margin_r, line.margin_t or line.margin_b}, ","),
		line.encoding, table.concat({line.scale_x, line.scale_y, line.spacing, line.angle}, ","),
		table.concat({line.borderstyle, line.outline, line.shadow}, ",")}
	if abi.velnosub_abi_style_write(h, index, table.concat(fields, "|")) ~= 0 then
		error(hatasi("style_write"), 2)
	end
end

local function subs_nesne(h, dosya_yolu)
	local nev = abi.velnosub_abi_event_count(h)
	if nev < 0 then error(hatasi("event_count"), 3) end
	local nsty = abi.velnosub_abi_style_count(h)
	if nsty < 0 then error(hatasi("style_count"), 3) end
	local bilgi = bilgi_satirlari(dosya_yolu)
	local nbilgi = #bilgi
	local ofset = nbilgi + nsty
	local toplam = function() return ofset + nev end
	-- sanal dizin okuma: 1..nbilgi info, +nsty stil, kalanı olay satırı
	local satir_virtual = function(i)
		if i <= nbilgi then
			local b = bilgi[i]
			return {
				class = "info",
				key = b.key,
				value = b.value,
				raw = b.raw,
				section = "[Script Info]",
			}
		elseif i <= ofset then
			return stil_nesne(h, i - nbilgi - 1)
		end
		return satir_oku(h, i - ofset - 1)
	end
	-- newproxy:userdata satır görünümü — LuaJIT'te tablo __len güvenilmez
	-- (#subs array part'a bakar); userdata metadizisinde __len işler
	local proxy = newproxy(true)
	local mt = getmetatable(proxy)
	mt.__index = function(_, i)
		-- P5 dilim V: dizin uzayı upstream (LuaAssFile ObjectIndexRead)
		if type(i) == "string" then
			if i == "n" then
				-- upstream 'n' = lines.size() (tüm satır uzayı)
				return toplam()
			end
			if i == "styles" then
				-- P5 dilim 1: karaskel hattı — stiller okuma proxy'si
				return stiller_nesne(h)
			end
			if i == "script_resolution" then
				-- P5 dilim 2: upstream kardeşliği (değer bilgi listesinden)
				return function()
					return cozunurluk_oku(bilgi)
				end
			end
			if i == "append" then
				return function(...)
					for j = 1, select("#", ...) do
						proxy:insert_line(toplam() + 1, select(j, ...))
					end
				end
			elseif i == "delete" then
				return function(...)
					local positions = { ... }
					table.sort(positions, function(a, b) return a > b end)
					local last
					for _, position in ipairs(positions) do
						if position ~= last then
							proxy:delete_line(position)
							last = position
						end
					end
				end
			elseif i == "insert_line" then
				return function(_, konum, satir)
					local v = tam_sayi(konum)
					local o0 = v and (v - ofset) or nil
					if not o0 or o0 < 1 or o0 > nev + 1 then
						error(("insert_line: konum %s bilgi/stil "
						       .. "bölgesinde veya dışarıda (olay bölgesi 1..%d)")
						      :format(tostring(konum), nev + 1), 2)
					end
					if type(satir) ~= "table" or satir.text == nil then
						error("insert_line: satır tablosu .text gerekli", 2)
					end
					-- P5.2 dilim: zaman alanları ms tamsayısı veya ASS
					-- dizgesi olabilir; ABI ASS dizgesi ister → çevir
					local bas = type(satir.start_time) == "number"
						and ms_zaman(satir.start_time)
						or tostring(satir.start_time or "")
					local son = type(satir.end_time) == "number"
						and ms_zaman(satir.end_time)
						or tostring(satir.end_time or "")
					if abi.velnosub_abi_line_insert(h, o0 - 1,
					   tostring(satir.text), bas, son,
					   satir.style and tostring(satir.style) or "") ~= 0 then
						error(hatasi("insert_line"), 2)
					end
					nev = nev + 1
					set_dialogue_fields(h, o0 - 1, satir)
				end
			elseif i == "delete_line" then
				return function(_, konum)
					local v = tam_sayi(konum)
					local o0 = v and (v - ofset) or nil
					if not o0 or o0 < 1 or o0 > nev then
						error(("delete_line: konum %s bilgi/stil "
						       .. "bölgesinde veya dışarıda (olay bölgesi 1..%d)")
						      :format(tostring(konum), nev), 2)
					end
					if abi.velnosub_abi_line_delete(h, o0 - 1) ~= 0 then
						error(hatasi("delete_line"), 2)
					end
					nev = nev - 1
				end
			elseif i == "n_lines" then
				return nev
			end
			return nil
		end
		local i0 = tam_sayi(i)
		if not i0 or i0 < 1 or i0 > toplam() then
			-- upstream CheckBounds mesajı bire bir
			error("Requested out-of-range line from subtitle file: "
			      .. tostring(i), 2)
		end
		return satir_virtual(i0)
	end
	mt.__newindex = function(_, i, satir)
		local i0 = tam_sayi(i)
		if i0 and type(satir) == "table" and satir.class == "style" then
			if i0 < -nbilgi and -i0 <= ofset + 1 then
				local position = -i0 - nbilgi - 1
				local index = abi.velnosub_abi_style_add(h, satir.name)
				if index < 0 then error(hatasi("style_add"), 2) end
				write_style(h, index, satir)
				if abi.velnosub_abi_move_last_style(h, position) ~= 0 then
					error(hatasi("style_insert"), 2)
				end
				nsty = nsty + 1
				ofset = ofset + 1
				return
			elseif i0 > nbilgi and i0 <= ofset then
				write_style(h, i0 - nbilgi - 1, satir)
				return
			end
		end
		if not i0 or i0 <= ofset or i0 > toplam() then
			error("Requested out-of-range line from subtitle file: " .. tostring(i), 2)
		end
		local j0 = i0 - ofset
		if type(satir) ~= "table" then
			error("satır ataması tablo olmalı (" .. type(satir) .. ")", 2)
		end
		set_dialogue_fields(h, j0 - 1, satir)
		-- P5.2: alan yazımı — text flyweight vekiliyle, zamanlar ms
		-- tamsayısıyla; verilmeyen alanlar mevcut değerinde kalır
		if satir.text ~= nil then
			if abi.velnosub_abi_edit_line(h, j0 - 1, tostring(satir.text)) ~= 0 then
				error(hatasi("edit_line"), 2)
			end
		end
		if satir.start_time ~= nil or satir.end_time ~= nil then
			local mevcut = oku(abi.velnosub_abi_line_times, h, j0 - 1)
			if not mevcut then error(hatasi("line_times"), 2) end
			local zb, zs = mevcut:match("^(.*) / (.*)$")
			local ms_bas = zaman_ms(zb)
			local ms_son = zaman_ms(zs)
			if not ms_bas or not ms_son then
				error(("zaman dizgesi ASS biçiminde değil: %s"):format(mevcut), 2)
			end
			if type(satir.start_time) == "number" then
				ms_bas = math.floor(satir.start_time)
			elseif type(satir.start_time) == "string" then
				ms_bas = zaman_ms(satir.start_time)
				if not ms_bas then
					error(("start_time ASS biçiminde değil: %s")
					      :format(tostring(satir.start_time)), 2)
				end
			elseif satir.start_time ~= nil then
				error("start_time tip: ms sayısı veya ASS dizgesi", 2)
			end
			if type(satir.end_time) == "number" then
				ms_son = math.floor(satir.end_time)
			elseif type(satir.end_time) == "string" then
				ms_son = zaman_ms(satir.end_time)
				if not ms_son then
					error(("end_time ASS biçiminde değil: %s")
					      :format(tostring(satir.end_time)), 2)
				end
			elseif satir.end_time ~= nil then
				error("end_time tip: ms sayısı veya ASS dizgesi", 2)
			end
			if abi.velnosub_abi_line_times_set(h, j0 - 1, ms_bas, ms_son) ~= 0 then
				error(hatasi("line_times_set"), 2)
			end
		end
	end
	mt.__len = function()
		return toplam()
	end
	-- P5 dilim V: ObjectIPairs karşılığı (upstream auto4 - 5.2 uyum
	-- LuaJIT'te __ipairs userdata'da da işler)
	mt.__ipairs = function()
		local i = 0
		return function()
			if i >= toplam() then return nil end
			i = i + 1
			return i, satir_virtual(i)
		end
	end
	return proxy, ofset, nev
end

-- P5 dilim 4: aegisub.util modülü — upstream automation/include/aegisub/
-- util.moon gövdeleri birebir saf-Lua kardeşlik (upstream dağıtımda bu
-- dosya moonscript derlemesiyle util.lua olarak paketlenir; kaynakta
-- derlenmişi yok olduğundan require 'aegisub.util' preload ile yakalanır)
package.preload["aegisub.util"] = function()
	local sformat = string.format
	local util = {}
	local function kontrol_t(tbl)
		if type(tbl) ~= "table" then
			error(("tablo gerekli (%s)"):format(type(tbl)), 3)
		end
	end
	local function kontrol_s(s)
		if type(s) ~= "string" then
			error(("dizge gerekli (%s)"):format(type(s)), 3)
		end
	end
	-- sığ kopya (upstream: {k, v for k, v in pairs tbl})
	function util.copy(tbl)
		kontrol_t(tbl)
		local cikti = {}
		for k, v in pairs(tbl) do cikti[k] = v end
		return cikti
	end
	-- derin kopya (dolaşımlı yapı tutarlı — upstream seen haritası)
	function util.deep_copy(tbl)
		kontrol_t(tbl)
		local gorulen = {}
		local function kopya(val)
			if type(val) ~= "table" then return val end
			if gorulen[val] then return gorulen[val] end
			gorulen[val] = val
			local c = {}
			for k, v in pairs(val) do c[k] = kopya(v) end
			return c
		end
		return kopya(tbl)
	end
	-- &HBBGGRR& biçimi
	function util.ass_color(r, g, b)
		return sformat("&H%02X%02X%02X&", b, g, r)
	end
	function util.ass_alpha(a) return sformat("&H%02X&", a) end
	function util.ass_style_color(r, g, b, a)
		return sformat("&H%02X%02X%02X%02X", a, b, g, r)
	end
	-- ASS renginden bileşenler (upstream üç deneme: stil/renk/alfa/HTML)
	function util.extract_color(s)
		kontrol_s(s)
		local a, b, g, r
		a, b, g, r = s:match("&H(%x%x)(%x%x)(%x%x)(%x%x)")
		if a then
			return tonumber(r, 16), tonumber(g, 16), tonumber(b, 16),
			       tonumber(a, 16)
		end
		b, g, r = s:match("&H(%x%x)(%x%x)(%x%x)&")
		if b then
			return tonumber(r, 16), tonumber(g, 16), tonumber(b, 16), 0
		end
		a = s:match("&H(%x%x)&")
		if a then return 0, 0, 0, tonumber(a, 16) end
		r, g, b, a = s:match("#(%x%x)(%x?%x?)(%x?%x?)(%x?%x?)")
		if r then
			return tonumber(r, 16), tonumber(g, 16) or 0,
			       tonumber(b, 16) or 0, tonumber(a, 16) or 0
		end
	end
	function util.alpha_from_style(scolor)
		kontrol_s(scolor)
		return util.ass_alpha(select(4, util.extract_color(scolor)))
	end
	function util.color_from_style(scolor)
		kontrol_s(scolor)
		local r, g, b = util.extract_color(scolor)
		return util.ass_color(r or 0, g or 0, b or 0)
	end
	-- HSV → RGB (upstream Hi indeks dalları; doygunluk 0 → gri)
	function util.HSV_to_RGB(H, S, V)
		local r, g, b = 0, 0, 0
		if S == 0 then
			r = util.clamp(V * 255, 0, 255)
			g, b = r, r
		else
			H = math.abs(H) % 360
			local Hi = math.floor(H / 60)
			local f = H / 60.0 - Hi
			local p = V * (1 - S)
			local q = V * (1 - f * S)
			local t = V * (1 - (1 - f) * S)
			if Hi == 0 then
				r, g, b = V * 255.0, t * 255.0, p * 255.0
			elseif Hi == 1 then
				r, g, b = q * 255.0, V * 255.0, p * 255.0
			elseif Hi == 2 then
				r, g, b = p * 255.0, V * 255.0, t * 255.0
			elseif Hi == 3 then
				r, g, b = p * 255.0, q * 255.0, V * 255.0
			elseif Hi == 4 then
				r, g, b = t * 255.0, p * 255.0, V * 255.0
			elseif Hi == 5 then
				r, g, b = V * 255.0, p * 255.0, q * 255.0
			else
				error("math.floor(H % 360 / 60) should be [0, 6), is "
				      .. tostring(Hi) .. "?")
			end
		end
		return r, g, b
	end
	-- HSL → RGB (Gundamn katkısı; upstream bileşen fonksiyonuyla)
	function util.HSL_to_RGB(H, S, L)
		local r, g, b
		H = math.abs(H) % 360
		S = util.clamp(S, 0, 1)
		L = util.clamp(L, 0, 1)
		if S == 0 then
			r, g, b = L, L, L
		else
			local Q = (L < 0.5) and (L * (1.0 + S)) or (L + S - (L * S))
			local P = 2.0 * L - Q
			local Hk = H / 360
			local Tr, Tg, Tb
			if Hk < 1 / 3 then
				Tr, Tg, Tb = Hk + 1 / 3, Hk, Hk + 2 / 3
			elseif Hk > 2 / 3 then
				Tr, Tg, Tb = Hk - 2 / 3, Hk, Hk - 1 / 3
			else
				Tr, Tg, Tb = Hk + 1 / 3, Hk, Hk - 1 / 3
			end
			local function bileşen(T)
				if T < 1 / 6 then
					return P + ((Q - P) * 6.0 * T)
				elseif 1 / 6 <= T and T < 1 / 2 then
					return Q
				elseif 1 / 2 <= T and T < 2 / 3 then
					return P + ((Q - P) * (2 / 3 - T) * 6.0)
				else
					return P
				end
			end
			r, g, b = bileşen(Tr), bileşen(Tg), bileşen(Tb)
		end
		return math.floor(r * 255 + 0.5), math.floor(g * 255 + 0.5),
		       math.floor(b * 255 + 0.5)
	end
	function util.trim(s)
		kontrol_s(s)
		return (s:gsub("^%s*(.-)%s*$", "%1"))
	end
	function util.headtail(s)
		kontrol_s(s)
		local a, b, bas, kuyruk = s:find("(.-)%s+(.*)")
		if a then return bas, kuyruk else return s, "" end
	end
	function util.words(s)
		kontrol_s(s)
		return function()
			if s == "" then return nil end
			local bas, kuyruk = util.headtail(s)
			s = kuyruk
			return bas
		end
	end
	function util.clamp(val, min, max)
		if val < min then return min
		elseif val > max then return max
		else return val end
	end
	function util.interpolate(pct, min, max)
		if pct <= 0 then return min
		elseif pct >= 1 then return max
		else return pct * (max - min) + min end
	end
	function util.interpolate_color(pct, first, last)
		local r1, g1, b1 = util.extract_color(first)
		local r2, g2, b2 = util.extract_color(last)
		return util.ass_color(util.interpolate(pct, r1, r2),
		                      util.interpolate(pct, g1, g2),
		                      util.interpolate(pct, b1, b2))
	end
	function util.interpolate_alpha(pct, first, last)
		return util.ass_alpha(util.interpolate(pct,
			select(4, util.extract_color(first)),
			select(4, util.extract_color(last))))
	end
	return util
end

-- ---- aegisub.dialog.display: dialog tanım tablosu → ABI mini DSL ------
-- kurallar (faz4 P4.5 III DSL): ctl|sınıf|ad|başlik|değer[|ek] ;
-- label 4 hücreli değersiz; intedit/floatedit ek = min,max ;
-- dropdown ek = öğeler ';' ayırımlı ; checkbox değer 0/1.
local function deger_dizgesi(c)
	local sinif = c.class or ""
	local deger = c.value
	if sinif == "checkbox" then
		deger = deger and "1" or "0"
	elseif deger == nil then
		if sinif == "dropdown" and type(c.items) == "table" then
			deger = tostring(c.items[1] or "")
		elseif sinif == "edit" or sinif == "textbox" then
			deger = tostring(c.text or "")
		elseif sinif == "intedit" or sinif == "floatedit" then
			deger = "0"
		else
			deger = ""
		end
	else
		deger = tostring(deger)
	end
	return deger
end

local function kontrol_satiri(c)
	local sinif = c.class or ""
	local ad = tostring(c.name or "")
	local baslik = tostring(c.label or "")
	if sinif == "label" then
		return "ctl|label|" .. ad .. "|" .. baslik
	end
	local satir = "ctl|" .. sinif .. "|" .. ad .. "|" .. baslik .. "|"
	             .. deger_dizgesi(c)
	if sinif == "intedit" or sinif == "floatedit" then
		satir = satir .. "|" .. tostring(c.min or -2147483648) .. "," .. tostring(c.max or 2147483647)
	elseif sinif == "dropdown" then
		local ogeler = {}
		for _, o in ipairs(type(c.items) == "table" and c.items or {}) do
			ogeler[#ogeler + 1] = tostring(o)
		end
		satir = satir .. "|" .. table.concat(ogeler, ";")
	end
	return satir
end

-- okuma cevabında tip dönüşümü: intedit/floatedit → sayı; checkbox → bool
local function deger_coz(c, dizge)
	local sinif = c.class or ""
	if sinif == "checkbox" then
		return dizge == "1"
	elseif sinif == "intedit" then
		local n = tam_sayi(tonumber(dizge))
		return n or dizge
	elseif sinif == "floatedit" then
		local n = tonumber(dizge)
		return n or dizge
	end
	return dizge
end

local cevap_btn = nil      -- pompadan gelen düğme seçimi (1-taban)
local cevap_vals = nil     -- pompadan gelen ad→değer tablosu

local function display(dlg, buttons)
	assert(type(dlg) == "table", "dialog tanımı tablo olmalı")
	local satirlar = { "# aegisub.dialog pompası (P5.2)" }
	for _, c in ipairs(dlg) do
		satirlar[#satirlar + 1] = kontrol_satiri(c)
	end
	local dugmeler = buttons or { "Ok" }
	for _, b in ipairs(dugmeler) do
		satirlar[#satirlar + 1] = "buton|" .. tostring(b)
	end
	local cd = abi.velnosub_abi_dialog_open(table.concat(satirlar, "\n") .. "\n")
	if cd < 0 then
		error(hatasi("dialog_open"), 2)
	end
	local adet = abi.velnosub_abi_dialog_count(cd)
	local siniflar, adlar = {}, {}
	for i = 0, adet - 1 do
		local t, e = oku(abi.velnosub_abi_dialog_ctl, cd, i)
		if not t then error(e, 2) end
		local haneler = hata_ayikla(t)
		siniflar[i] = haneler[1]
		adlar[i] = haneler[2]
		if cevap_vals and adlar[i] ~= "" then
			local cevap = cevap_vals[adlar[i]]
			if cevap ~= nil then
				local dizge = cevap
				if type(cevap) == "boolean" then
					dizge = cevap and "1" or "0"
				end
				if abi.velnosub_abi_dialog_set(cd, i, tostring(dizge)) ~= 0 then
					local e2 = hatasi("dialog_set " .. adlar[i])
					abi.velnosub_abi_dialog_close(cd)
					error(e2, 2)
				end
			end
		end
	end
	local secim = cevap_btn or 1
	if aegisub.__interactive then
		secim = coroutine.yield(cd)
	end
	if abi.velnosub_abi_dialog_show(cd, secim - 1) < 0 then
		local e = hatasi("dialog_show")
		abi.velnosub_abi_dialog_close(cd)
		error(e, 2)
	end
	local vals = {}
	for i = 0, adet - 1 do
		local t, e = oku(abi.velnosub_abi_dialog_ctl, cd, i)
		if not t then error(e, 2) end
		local haneler = hata_ayikla(t)
		vals[adlar[i]] = deger_coz({ class = siniflar[i] }, haneler[4] or "")
	end
	local btnmetin, e = oku(abi.velnosub_abi_dialog_button, cd, secim - 1)
	abi.velnosub_abi_dialog_close(cd)
	if not btnmetin then error(e, 2) end
	return btnmetin, vals
end

-- ---- makro kayıtları -------------------------------------------------
local makrolar = {}
local filtreler = {}
-- P5.2 dilim B: pump açık dosyayı burada tutar (aegisub.file_name kolu)
local acik_dosya_yolu = nil

local function register_macro(ad, aciklama, isleme, denetim)
	makrolar[ad] = {
		aciklama = aciklama,
		isleme = isleme,
		denetim = denetim,
	}
	print(("[AUSR] makro kaydı: %s (%s)"):format(ad, aciklama or ""))
end

function aegisub.__macro_names(filters)
	local names = {}
	for name in pairs(filters and filtreler or makrolar) do
		if type(name) == "string" and not name:find("[\r\n%z]") then
			names[#names + 1] = name
		end
	end
	table.sort(names)
	return table.concat(names, "\n")
end

-- Uygulama makroyu geçici belge tutamacı üzerinde çalıştırır.
function aegisub.__run_on_handle(h, path, name, row)
	local macro = assert(makrolar[name], "makro kayıtlı değil: " .. tostring(name))
	local subs, offset = subs_nesne(h, path)
	acik_dosya_yolu = path
	local active = row + offset
	local selected = {}
	for _, index in ipairs(context.selected or {}) do
		selected[#selected + 1] = index + offset
	end
	if #selected == 0 then selected[1] = active end
	if macro.denetim and not macro.denetim(subs, selected, active) then
		error("makro mevcut seçim için kullanılamıyor")
	end
	macro.isleme(subs, selected, active)
end

function aegisub.__run_filter(h, path, name)
	local filter = assert(filtreler[name], "filtre kayıtlı değil: " .. tostring(name))
	local subs = subs_nesne(h, path)
	acik_dosya_yolu = path
	local settings = filter.settings and filter.settings(subs, false) or {}
	if type(settings) == "table" then
		local defaults = {}
		for _, field in ipairs(settings) do
			if field.name then defaults[field.name] = field.value end
		end
		settings = defaults
	end
	filter.run(subs, settings)
end

-- ---- pompa: arg tablosundan --ass/--macro/--btn/--val/--sel/--save -----
local function arg_ayikla()
	local p = { val = {}, sel = {} }
	local a = aegisub.arg or {}
	local i = 1
	while a[i] do
		local k = tostring(a[i])
		if k == "--ass" or k == "--macro" or k == "--btn" or k == "--save"
		   or k == "--sel" then
			local v = a[i + 1]
			if k == "--ass" then p.ass = v
			elseif k == "--macro" then p.makro = v
			elseif k == "--btn" then p.btn = tonumber(v) or 1
			elseif k == "--save" then p.save = v
			elseif k == "--sel" then p.sel[#p.sel + 1] = tonumber(v) or 1
			end
			i = i + 2
		elseif k == "--val" then
			local ad, deger = tostring(a[i + 1] or ""):match("^(.-)=(.*)$")
			if ad ~= "" then p.val[ad] = deger end
			i = i + 2
		else
			i = i + 1
		end
	end
	return p
end

function aegisub.__pump()
	local p = arg_ayikla()
	assert(p.ass, "--ass yok: pump dosyasız koşamaz")
	local cfg = os.getenv("VELNOSUB_CONFIG_JSON") or "default_config.json"
	if abi.velnosub_abi_init(cfg) ~= 0 then
		error(hatasi("init"), 0)
	end
	print("[AUS0] yapılandırma hazır (" .. cfg .. ")")
	local h = abi.velnosub_abi_open(p.ass)
	if h < 0 then
		error(hatasi("open " .. p.ass), 0)
	end
	local adet = abi.velnosub_abi_event_count(h)
	acik_dosya_yolu = p.ass
	print(("[AUS1] dosya açıldı: %s (satır %d, seçim %s, makro %s)")
	      :format(p.ass, adet, tostring(#p.sel or 0), tostring(p.makro)))
	local subs, s_ofset = subs_nesne(h, p.ass)
	cevap_vals = p.val
	cevap_btn = p.btn
	if p.makro then
		local m = makrolar[p.makro]
		assert(m, "makro kayıtlı değil: " .. tostring(p.makro))
		-- P5 dilim V: seçim upstream selected_rows ile tam-uzay dizine
		-- çevrilir (Info+Stiller ofseti eklenir) — makrolar subs[azenir]
		local sel = {}
		for _, d in ipairs(#p.sel > 0 and p.sel or { 1 }) do
			sel[#sel + 1] = (tam_sayi(d) or 0) + s_ofset
		end
		if #sel == 0 then sel = { s_ofset + 1 } end
		local okk, err = pcall(m.isleme, subs, sel, sel[1] or s_ofset + 1)
		if not okk then
			abi.velnosub_abi_close(h)
			error("makro hatası: " .. tostring(err), 0)
		end
		print("[AUS2] makro koştu: " .. p.makro)
	end
	if p.save then
		if abi.velnosub_abi_save(h, p.save) ~= 0 then
			local e = hatasi("save")
			abi.velnosub_abi_close(h)
			error(e, 0)
		end
		print("[AUS3] yazıldı: " .. p.save)
		print("[AUS4a] yeniden açılış öncesi")
		local h2 = abi.velnosub_abi_open(p.save)
		print("[AUS4b] yeniden açıldı tutamaç: " .. tostring(h2))
		assert(h2 >= 0, hatasi("yeniden açılış"))
		local adet2 = abi.velnosub_abi_event_count(h2)
		print("[AUS4c] olay sayısı: " .. tostring(adet2))
		local adet2 = abi.velnosub_abi_event_count(h2)
		assert(adet2 == adet,
			("kalıcılık: satır sayısı değişti %d → %d"):format(adet, adet2))
		local son = satir_oku(h2, math.min(adet, 1) - 1)
		print(("[AUS4] kalıcılık: yeniden açılış satır 1: %s"):format(son.text))
		for _, si in ipairs(p.sel and #p.sel > 0 and p.sel or { 1 }) do
			local s2 = satir_oku(h2, si - 1)
			print(("[AUSB] yeniden açılış satır %d: %s")
			      :format(si, s2.text))
		end
		abi.velnosub_abi_close(h2)
	end
	cevap_vals = nil
	cevap_btn = nil
	abi.velnosub_abi_close(h)
	print("[AUS5] pump tamam")
end

-- P5.3: aegisub 2.x include() — include dizininden BOM temizli yükleme
-- (upstream autoload scriptleri bu konvansiyonu kullanıyor)
function include(ad)
	local kurulu = os.getenv("VELNOSUB_AEGIINC") or "share/lua/inc"
	local roots = { script_dir or false, user_modules or false }
	for root in kurulu:gmatch("[^:;]+") do roots[#roots + 1] = root end
	for _, d in ipairs(roots) do
		if d then
			local yol = d .. "/" .. tostring(ad)
			local ff = io.open(yol, "rb")
			if ff then
				local metin = ff:read("*a") or ""
				ff:close()
				-- BOM (EF BB BF) yut
				if metin:sub(1, 3) == "\239\187\191" then
					metin = metin:sub(4)
				end
				local yuk, hata = loadstring(metin, "@" .. tostring(ad))
				if not yuk then
					error("include hatası (" .. ad .. "): " .. tostring(hata), 2)
				end
				yuk()
				return true
			end
		end
	end
	error("include yok: " .. tostring(ad) .. " (" .. kurulu .. ")")
end

-- P5 dilim 4: unicode modülü — upstream automation/include/aegisub/
-- unicode.moon kardeşliği (karaskel hattı); require 'aegisub.unicode'
-- yolu package.preload ile yakalanır (unicode.lua bunu ister)
package.preload = package.preload or {}
if not aegisub.__native_modules then
package.preload["aegisub.unicode"] = function()
	local unicode = {}
	-- byte genişliği: s'in i'inci baytında başlayan karakterin uzunluğu
	-- (upstream: b<128→1, <224→2, <240→3, yoksa 4; b nil→1)
	function unicode.charwidth(s, i)
		if type(s) ~= "string" then
			error(("charwidth: dizge gerekli (%s)"):format(type(s)), 2)
		end
		local b = s:byte(i or 1)
		if not b then return 1
		elseif b < 128 then return 1
		elseif b < 224 then return 2
		elseif b < 240 then return 3
		else return 4 end
	end
	-- karakter dolaşımı: (karakter, sıra) çiftleri
	function unicode.chars(s)
		local i, ad = 1, 0
		return function()
			if i > #s then return nil end
			local j = i
			ad = ad + 1
			i = i + unicode.charwidth(s, i)
			return s:sub(j, i - 1), ad
		end
	end
	-- karakter sayısı (O(n))
	function unicode.len(s)
		local n = 0
		for _ in unicode.chars(s) do n = n + 1 end
		return n
	end
	-- ilk karakterin kod noktası (upstream naif çözüm, girdi geçerli varsayım)
	function unicode.codepoint(s)
		local b = s:byte(1)
		if not b then return nil end
		if b < 128 then return b end
		local res, w
		if b < 224 then
			res, w = b - 192, 2
		elseif b < 240 then
			res, w = b - 224, 3
		else
			res, w = b - 240, 4
		end
		for i = 2, w do
			res = res * 64 + (s:byte(i) or 0) - 128
		end
		return res
	end
	-- büyük/küçük katlama: upstream aegisub.__unicode_impl (FFI doğal)
	-- mobil hatta paketlenmedi — dürüst red
	function unicode.to_upper_case(s)
		error("aegisub.unicode.to_upper_case: __unicode_impl doğal kolu "
		      .. "mobil hatta paketli değil", 2)
	end
	unicode.to_lower_case = unicode.to_upper_case
	unicode.to_fold_case = unicode.to_upper_case
	return unicode
end
end

-- ---- yüzey monte ----------------------------------------------------
local function file_dialog(title, default_dir, default_file, field, action)
	if not aegisub.__interactive then return nil end
	local prefix = default_dir and default_dir ~= "" and (default_dir .. "/") or ""
	local button, values = display({
		{class = "label", label = title},
		{class = "edit", name = field, value = prefix .. (default_file or "")},
	}, {action, "Vazgeç"})
	local path = values[field]
	if button == action and path and path ~= "" then return path end
end

aegisub.dialog = {
	display = display,
	open = function(title, default_dir, default_file, wildcard, multiple)
		if multiple then error("Mobil dosya seçicisi tek dosya açar", 2) end
		return file_dialog(title or "Dosya aç", default_dir, default_file, "__velnosub_open_file", "Dosya seç")
	end,
	save = function(title, default_dir, default_file)
		return file_dialog(title or "Dosya kaydet", default_dir, default_file, "__velnosub_save_file", "Kaydet")
	end,
}
aegisub.register_macro = register_macro
aegisub.unregister_macro = function(a) makrolar[a] = nil end
aegisub.progress = {
	set = function() end,
	set_task = function(s) aegisub.log("progress: " .. tostring(s)) end,
	task = function(s) aegisub.log("progress: " .. tostring(s)) end,
	is_cancelled = function() return false end,
	title = function() end,
}
aegisub.debug = {
	out = function(...)
		local n = select("#", ...)
		if n >= 2 and type(select(2, ...)) == "string" then
			local ok, cikti = pcall(string.format, select(2, ...), select(3, ...))
			aegisub.log(ok and cikti or select(2, ...))
		elseif n >= 1 then
			aegisub.log(tostring(select(1, ...)))
		end
	end,
	mode = function() end,
}
-- P5.3: geri kalan aegisub.* yüzey katmanı
aegisub.set_undo_point = function(ad)
	aegisub.log("undo noktası (mobil hatta kayıt yok): " .. tostring(ad))
end
aegisub.register_filter = function(name, description, priority, run, settings)
	filtreler[name] = {run = run, settings = settings}
end
aegisub.cancel = function() error("makro iptal edildi", 0) end
aegisub.lua_automation_version = 4
local video = aegisub.__video
aegisub.__video = nil
if video then
	video.times = context.times or video.times
	video.keyframes = context.keyframes or video.keyframes
end
aegisub.frame_from_ms = function(ms)
	ms = assert(tam_sayi(ms), "frame_from_ms: ms tamsayı olmalı")
	if not video or #video.times == 0 then return nil end
	local first, last = 1, #video.times
	while first < last do
		local mid = math.floor((first + last + 1) / 2)
		if video.times[mid] <= ms then first = mid else last = mid - 1 end
	end
	return first - 1
end
aegisub.ms_from_frame = function(frame)
	frame = assert(tam_sayi(frame), "ms_from_frame: kare tamsayı olmalı")
	return video and video.times[frame + 1] or nil
end
aegisub.video_size = function()
	if video then return video.width, video.height end
end
aegisub.keyframes = function()
	local keys = {}
	if video then
		for index, key in ipairs(video.keyframes) do keys[index] = key end
	end
	return keys
end
aegisub.file_name = function()
	if not acik_dosya_yolu then return nil end
	return tostring(acik_dosya_yolu):match("[^/\\]+$")
		or tostring(acik_dosya_yolu)
end
aegisub.gettext = function(s) return tostring(s) end
-- P5.2 dilim C: aegisub.text_extents — upstream auto4 ölçüm kolu
-- (style tablosunu bekler: class=="style"; ölçüm ABI FreeType koluyla)
aegisub.text_extents = function(st, metin)
	if type(st) ~= "table" then
		error("text_extents: 1. argüman stil tablosu olmalı", 2)
	end
	if tostring(st.class or ""):lower() ~= "style" then
		error("Not a style entry", 0)
	end
	local yol = os.getenv("VELNOSUB_FONT") or "./DejaVuSans.ttf"
	local out = ffi.new("double[4]")
	local rc = abi.velnosub_abi_text_extents(
		yol,
		tonumber(st.fontsize) or 16,
		st.bold and 1 or 0,
		st.italic and 1 or 0,
		tonumber(st.spacing) or 0,
		tonumber(st.scale_x) or 100,
		tonumber(st.scale_y) or 100,
		tostring(metin or ""),
		out)
	if rc ~= 0 then
		error(hatasi("text_extents"), 0)
	end
	return out[0], out[1], out[2], out[3]
end
-- ---- P5 dilim 3: aegisub.parse_karaoke_data ---------------------------
-- upstream AssKaraoke::SetLine(dia, false, false) saflua kardeşliği:
-- blok dolaşımı: düz metin syl.text'e; '!' yorum bloğu ve çizim devri
-- ('\\p1'-'\\p0') ovr dürüst parçaga; k-tag (ad '\\k' öneki, büyük/küçük)
-- yenibek: ovr kapanış '}' + \K→\kf + (dur>0||text≠"") push + tag/start/dur
-- son push koşulsuz; auto4 kara[0] boş sibek sabitine uyar
local function ovr_es(ovr, off, str)
	for _, o in ipairs(ovr) do
		if o.off == off then
			o.str = o.str .. str
			return
		end
	end
	ovr[#ovr + 1] = { off = off, str = str }
end

local function kara_split(metin)
	local metinDurum = type(metin) == "string" and metin or tostring(metin)
	local sibekler = {}
	local syl = {
		tag = "\\k", bas = 0, sure = 0, parcalar = {}, ovr = {}, uzn = 0,
	}
	-- blok dolaşımı
	local i, n = 1, #metinDurum
	local cizim = false
	while i <= n do
		local vi = metinDurum:find("{", i, true)
		if not vi then
			-- kalan düz metin
			local r = metinDurum:sub(i)
			if r ~= "" then
				if cizim then
					ovr_es(syl.ovr, syl.uzn, r)
				else
					syl.parcalar[#syl.parcalar + 1] = r
					syl.uzn = syl.uzn + #r
				end
			end
			break
		end
		if vi > i then
			local r = metinDurum:sub(i, vi - 1)
			if r ~= "" then
				if cizim then
					ovr_es(syl.ovr, syl.uzn, r)
				else
					syl.parcalar[#syl.parcalar + 1] = r
					syl.uzn = syl.uzn + #r
				end
			end
		end
		local vk = metinDurum:find("}", vi + 1, true)
		local ic = (vk and metinDurum:sub(vi + 1, vk - 1)) or ""
		i = (vk or n) + 1
		if ic:sub(1, 1) == "!" then
			-- yorum bloğu: tümü ovr (upstream COMMENT GetText '{!..}')
			ovr_es(syl.ovr, syl.uzn, "{" .. ic .. "}")
		elseif ic ~= "" then
			-- tag dolaşımı; '\\' sınırları (son token blok bitişine kadar)
			local t = {}
			local j = ic:find("\\", 1, true)
			while j do
				local vj = ic:find("\\", j + 1, true)
				local vj0 = vj or (#ic + 1)
				t[#t + 1] = ic:sub(j, vj0 - 1)
				j = vj
			end
			local chunk = nil -- {off, str}
			for _, tk in ipairs(t) do
				local ad = tk:match("^\\([%a]+)")
				local adkuc = ad and ad:lower() or ""
				if ad and adkuc:sub(1, 1) == "k" then
					-- k-tag: '}' kapanışı, \K → \kf, push, tag set
					if chunk then
						ovr_es(syl.ovr, chunk.off, chunk.str .. "}")
						chunk = nil
					end
					local kn = tk:match("^\\([%a]+)") -- gerçek ad
					if kn == "K" then kn = "kf" end
					local pv = tonumber(tk:match("^\\%a+([%-0-9]+)")) or 0
					pv = math.floor(pv)
					if syl.sure > 0 or syl.uzn > 0 then
						sibekler[#sibekler + 1] = {
							tag = syl.tag,
							bas = syl.bas,
							sure = syl.sure,
							parcalar = syl.parcalar,
							ovr = syl.ovr,
						}
						-- upstream push sonrası yalnız metin/ovr temizler;
						-- sure birikimi eski değerle baş zamanı toplar
						syl = { tag = syl.tag, bas = syl.bas, sure = syl.sure,
						         parcalar = {}, ovr = {}, uzn = 0 }
					end
					syl.tag = "\\" .. kn
					syl.bas = syl.bas + syl.sure
					syl.sure = pv * 10
				else
					-- normal tag: ovr yenikur; açılış sütunundan bildiğim
					-- upstream biçimi: "{" + tag dizileri + blockla "}"
					if not chunk then
						chunk = { off = syl.uzn, str = "{" }
					end
					chunk.str = chunk.str .. tk
				end
				-- çizim devri: \p1 (param ≠ 0) → düz metin ovr'a; \p0 kapar
				if ad == "p" then
					cizim = (tonumber(tk:match("^\\p(%-?%d+)")) or 0) ~= 0
				end
			end
			if chunk then
				ovr_es(syl.ovr, chunk.off, chunk.str .. "}")
				chunk = nil
			end
		end
	end
	-- son sibek: koşulsuz push (upstream syls.push_back(syl))
	sibekler[#sibekler + 1] = {
		tag = syl.tag, bas = syl.bas, sure = syl.sure,
		parcalar = syl.parcalar, ovr = syl.ovr,
	}
	-- GetText(false): düz metin + ovr Aralığı (upstream map sırası)
	for _, sy in ipairs(sibekler) do
		local tam = table.concat(sy.parcalar)
		local sirali = {}
		for _, o in ipairs(sy.ovr) do sirali[#sirali + 1] = o end
		table.sort(sirali, function(a, b) return a.off < b.off end)
		local wrote = {}
		local sod = 0
		for _, o in ipairs(sirali) do
			if o.off > sod then
				wrote[#wrote + 1] = tam:sub(sod + 1, o.off)
			end
			wrote[#wrote + 1] = o.str
			sod = o.off
		end
		wrote[#wrote + 1] = tam:sub(sod + 1)
		sy.text = table.concat(wrote)
		sy.text_stripped = tam
		sy.parcalar = nil
		sy.ovr = nil
		sy.uzn = nil
	end
	return sibekler
end

-- ÇALIŞMASI: satır dizin tablosundan kara kümesi; upstream auto4
-- kara[0] BOŞ sibek + 1..n sibek; alanlar ms tamsayı (satır bağıl)
aegisub.parse_karaoke_data = function(satir)
	if type(satir) ~= "table" then
		error("Can't convert a non-table value to AssEntry", 2)
	end
	if tostring(satir.class or ""):lower() ~= "dialogue" then
		error("Subtitle line must be a dialogue line", 2)
	end
	local sibekler = kara_split(tostring(satir.text or ""))
	local kara = {
		[0] = {
			duration = 0, start_time = 0, end_time = 0,
			tag = "", text = "", text_stripped = "",
		},
	}
	for ix, sy in ipairs(sibekler) do
		kara[ix] = {
			duration = sy.sure,
			start_time = sy.bas,
			end_time = sy.bas + sy.sure,
			tag = sy.tag,
			text = sy.text,
			text_stripped = sy.text_stripped,
		}
	end
	return kara
end

aegisub.project_properties = function()
	return {
		automation_scripts = false,
		export_filters = false,
		export_encoding = "",
		style_storage = 0,
		video_zoom = context.zoom or 100.0,
		ar_value = context.ratio or 0.0,
		scroll_position = -1,
		active_row = 0,
		ar_mode = 0,
		video_position = context.position or 0,
		audio_file = context.audio_file or "",
		video_file = context.video_file or "",
		timecodes_file = "",
		keyframes_file = "",
	}
end
aegisub.decode_path = function(path)
	local original = tostring(path)
	local token, suffix = original:match("^%?(%a+)(.*)$")
	if not token or (suffix ~= "" and not suffix:match("^[/\\]")) then
		return original
	end
	local have_lfs, lfs = pcall(require, "lfs")
	local cwd = have_lfs and lfs.currentdir() or "."
	local user = os.getenv("VELNOSUB_USER_DIR") or
		((os.getenv("HOME") or cwd) .. "/.velnosub")
	local roots = {
		user = user,
		["local"] = user,
		data = os.getenv("VELNOSUB_DATA_DIR") or cwd,
		script = script_dir or os.getenv("VELNOSUB_SCRIPT_DIR") or cwd,
		audio = parent_dir(context.audio_file),
		video = parent_dir(context.video_file),
		temp = os.getenv("VELNOSUB_CACHE") or os.getenv("TMPDIR") or "/tmp",
	}
	return roots[token] and (roots[token] .. suffix) or original
end
aegisub.__stub = nil
print("[AUST] aegisub yüzeyi gerçek ABI hattında (P5.1/P5.2)")
print("[AUST2] LuaJIT 5.2 uyum zemini: " .. tostring(table.pack ~= nil))
