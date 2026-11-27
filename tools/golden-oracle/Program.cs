// GOLDEN ORACLE for the C# WinForms app "Discord Game Hoofer" (Form1.cs).
// Every logic block below is copied VERBATIM from Form1.cs; the only changes are
// (1) the UI containers (ListBox) are replaced by plain List<T> that preserve insertion
//     order exactly like ListBox.Items, and
// (2) I/O side effects (Process.Start, File.Copy, MessageBox) are recorded instead of run.
// Nothing here touches the filesystem: Path.Combine / Path.GetFullPath on .NET Core are
// pure string operations.
using System.Diagnostics;
using System.Globalization;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace DiscordGameSpoofer
{
    // ---- verbatim from Form1.cs (lines 23-48) -------------------------------------------
    public class DiscordDetectableApplication
    {
        [JsonPropertyName("id")]
        public string Id { get; set; } = "";

        [JsonPropertyName("name")]
        public string Name { get; set; } = "";

        [JsonPropertyName("executables")]
        public List<DiscordExecutable> Executables { get; set; } = new();

        public override string ToString()
        {
            return Name;
        }
    }

    public class DiscordExecutable
    {
        [JsonPropertyName("name")]
        public string Name { get; set; } = "";

        [JsonPropertyName("os")]
        public string Os { get; set; } = "";
    }
    // -------------------------------------------------------------------------------------

    internal static class Program
    {
        // Form1.cs: field defaults + SetupApplicationAsync assignments, with appPath pinned.
        static string appPath = @"C:\DGF\app";
        static string gamePath = "";
        static string blankWindowPath = "";
        static Dictionary<string, int> statusCounts = new Dictionary<string, int>();
        static Dictionary<string, int> detailsModeCounts = new Dictionary<string, int>();

        static void Main(string[] args)
        {
            string snapshotPath = args.Length > 0 ? args[0] : "detectable.json";
            string outDir = args.Length > 1 ? args[1] : "golden";
            Directory.CreateDirectory(outDir);

            // --- culture setup: pin explicitly so the oracle is reproducible ---------------
            var culture = new CultureInfo("en-US");
            CultureInfo.DefaultThreadCurrentCulture = culture;
            CultureInfo.DefaultThreadCurrentUICulture = culture;
            CultureInfo.CurrentCulture = culture;
            CultureInfo.CurrentUICulture = culture;

            string json = File.ReadAllText(snapshotPath);

            // ---- LoadDetectableGamesAsync body, verbatim (network fetch replaced by file) --
            List<DiscordDetectableApplication>? games =
                JsonSerializer.Deserialize<List<DiscordDetectableApplication>>(json);

            List<DiscordDetectableApplication> allGames = new List<DiscordDetectableApplication>();
            List<DiscordDetectableApplication> gamesListItems = new List<DiscordDetectableApplication>();

            string apiGameCount = "0";
            if (games == null)
            {
                Console.Error.WriteLine("snapshot deserialized to null");
                return;
            }

            apiGameCount = games.Count.ToString(CultureInfo.InvariantCulture);

            games.Sort((a, b) => a.Name.CompareTo(b.Name));

            foreach (DiscordDetectableApplication game in games)
            {
                if (game.Executables.Count != 0)
                {
                    allGames.Add(game);
                    gamesListItems.Add(game);
                }
            }
            // -------------------------------------------------------------------------------

            // ---- SetupApplicationAsync: the parts that only compute paths -----------------
            string binPath = Path.Combine(appPath, "bin");
            gamePath = Path.Combine(binPath, "games");
            blankWindowPath = Path.Combine(binPath, "blank.exe");
            // -------------------------------------------------------------------------------

            var opts = new JsonWriterOptions { Indented = true, Encoder = System.Text.Encodings.Web.JavaScriptEncoder.UnsafeRelaxedJsonEscaping };

            // =========================== 1. sorted order ==================================
            var sortedIds = allGames.Select(g => g.Id).ToList();
            var sortedNames = allGames.Select(g => g.Name).ToList();

            // order comparison: culture-sensitive (what the app does) vs ordinal vs ordinal-ignorecase
            var idxCulture = Enumerable.Range(0, allGames.Count).ToList();
            var byOrdinal = Enumerable.Range(0, allGames.Count)
                .OrderBy(i => allGames[i].Name, StringComparer.Ordinal)
                .ToList();
            int posDiffOrdinal = 0, pairsDifferOrdinal = 0;
            var ordinalDivergenceExamples = new List<object>();
            for (int k = 0; k < idxCulture.Count; k++)
                if (idxCulture[k] != byOrdinal[k]) posDiffOrdinal++;

            // same measurement against OrdinalIgnoreCase (the pragmatic Rust alternative)
            var byOrdinalIgnoreCase = Enumerable.Range(0, allGames.Count)
                .OrderBy(i => allGames[i].Name, StringComparer.OrdinalIgnoreCase)
                .ToList();
            int posDiffOrdinalIC = 0, pairsDifferOrdinalIC = 0;
            var ordinalIcDivergenceExamples = new List<object>();
            for (int k = 0; k < idxCulture.Count; k++)
                if (idxCulture[k] != byOrdinalIgnoreCase[k]) posDiffOrdinalIC++;
            for (int k = 1; k < allGames.Count; k++)
            {
                string a = allGames[k - 1].Name, b = allGames[k].Name;
                int c = string.Compare(a, b, CultureInfo.CurrentCulture, CompareOptions.None);
                int o = string.Compare(a, b, StringComparison.OrdinalIgnoreCase);
                if ((c <= 0) != (o <= 0))
                {
                    pairsDifferOrdinalIC++;
                    if (ordinalIcDivergenceExamples.Count < 40)
                        ordinalIcDivergenceExamples.Add(new { prev = a, next = b, cultureCmp = c, ordinalIgnoreCaseCmp = o });
                }
            }
            // count adjacent pairs whose relative order differs between the two comparers
            for (int k = 1; k < allGames.Count; k++)
            {
                string a = allGames[k - 1].Name, b = allGames[k].Name;
                int c = string.Compare(a, b, CultureInfo.CurrentCulture, CompareOptions.None);
                int o = string.CompareOrdinal(a, b);
                bool cLe = c <= 0, oLe = o <= 0;
                if (cLe != oLe)
                {
                    pairsDifferOrdinal++;
                    if (ordinalDivergenceExamples.Count < 25)
                        ordinalDivergenceExamples.Add(new { prev = a, next = b, cultureCmp = c, ordinalCmp = o });
                }
            }

            Write(outDir, "golden_sorted_order.json", w =>
            {
                w.WriteStartObject();
                w.WriteNumber("count", allGames.Count);
                w.WriteNumber("apiGameCount", games.Count);
                w.WriteString("comparison", "string.CompareTo(string) -> CurrentCulture, CompareOptions.None");
                w.WriteString("culture", CultureInfo.CurrentCulture.Name);
                w.WriteStartArray("games");
                foreach (var g in allGames)
                {
                    w.WriteStartObject();
                    w.WriteString("id", g.Id);
                    w.WriteString("name", g.Name);
                    w.WriteNumber("exeCount", g.Executables.Count);
                    w.WriteEndObject();
                }
                w.WriteEndArray();
                w.WriteEndObject();
            });

            // =========================== 2. search filter ==================================
            // Form1.cs:270-280 -> string search = searchBox.Text.Trim().ToLower();
            //                   foreach (allGames) if (game.Name.ToLower().Contains(search))
            string[] queries = new string[]
            {
                "",
                " ",
                "   ",
                "\t",
                "\n",
                "\t \n ",
                "  minecraft  ",
                "MINECRAFT",
                "MiNeCrAfT",
                "counter-strike",
                "counter striKe",
                "é",
                "É",
                "pokémon",
                "POKÉMON",
                "straße",
                "STRASSE",
                "ı",
                "I",
                "i",
                "İ",
                "the ",
                " of ",
                "™",
                "あ",
                "ゲーム",
                "中文",
                "rocket league",
                "  Rocket   League ",
                "-",
                "0",
                "\u00A0",
                "zzzznotagame",
                "a",
                "ß",
            };

            Write(outDir, "golden_search.json", w =>
            {
                w.WriteStartObject();
                w.WriteString("casing", "string.ToLower() with CurrentCulture=" + CultureInfo.CurrentCulture.Name);
                w.WriteString("match", "String.Contains(string) = ordinal substring search");
                w.WriteStartArray("queries");
                foreach (string q in queries)
                {
                    // verbatim
                    string search = q.Trim().ToLower();

                    List<DiscordDetectableApplication> results = new List<DiscordDetectableApplication>();
                    foreach (DiscordDetectableApplication game in allGames)
                    {
                        if (game.Name.ToLower().Contains(search))
                        {
                            results.Add(game);
                        }
                    }

                    w.WriteStartObject();
                    w.WriteString("query", q);
                    w.WriteString("queryTrimmedLowered", search);
                    w.WriteNumber("count", results.Count);
                    w.WriteStartArray("ids");
                    foreach (var g in results) w.WriteStringValue(g.Id);
                    w.WriteEndArray();
                    // names are useful for eyeballing divergence; capped for size
                    w.WriteStartArray("firstNames");
                    foreach (var g in results.Take(10)) w.WriteStringValue(g.Name);
                    w.WriteEndArray();
                    w.WriteEndObject();
                }
                w.WriteEndArray();
                w.WriteEndObject();
            });

            // =========================== 2b. casing census =================================
            // Rust's str::to_lowercase() is culture-independent (Unicode full lowercase), so the
            // names where culture ToLower() differs from ToLowerInvariant() are exactly the rows
            // where a naive Rust port can diverge from this oracle.
            var casingDivergences = new List<object>();
            int nonAsciiNames = 0;
            foreach (var g in allGames)
            {
                if (g.Name.Any(ch => ch > 127)) nonAsciiNames++;
                string cultureLower = g.Name.ToLower();
                string invariantLower = g.Name.ToLowerInvariant();
                if (cultureLower != invariantLower)
                    casingDivergences.Add(new { id = g.Id, name = g.Name, cultureLower, invariantLower });
            }
            Write(outDir, "golden_casing.json", w =>
            {
                w.WriteStartObject();
                w.WriteNumber("loadedGameCount", allGames.Count);
                w.WriteNumber("namesWithNonAscii", nonAsciiNames);
                w.WriteNumber("namesWhereCultureLowerDiffersFromInvariantLower", casingDivergences.Count);
                w.WriteString("note", "culture ToLower() is what the app uses; Rust to_lowercase() behaves like ToLowerInvariant()");
                w.WriteStartArray("divergences");
                foreach (var d in casingDivergences) JsonSerializer.Serialize(w, d);
                w.WriteEndArray();
                w.WriteEndObject();
            });

            // =========================== 3+4. details + start path =========================
            Write(outDir, "golden_games.json", w =>
            {
                w.WriteStartObject();
                w.WriteNumber("count", allGames.Count);
                w.WriteString("gamePath", gamePath);
                w.WriteStartArray("games");
                foreach (var game in allGames)
                {
                    w.WriteStartObject();
                    w.WriteString("id", game.Id);
                    w.WriteString("name", game.Name);

                    // ---------- gamesList_SelectedIndexChanged, verbatim (283-318) ----------
                    var selectedGame = game;
                    StringBuilder details = new StringBuilder();
                    string detailsMode;
                    List<String> winGames = new List<String>();

                    if (selectedGame.Executables == null || selectedGame.Executables.Count == 0)
                    {
                        details.Append("No executable details found.");
                        detailsMode = "no-executables";
                    }
                    else
                    {
                        foreach (DiscordExecutable exe in selectedGame.Executables)
                        {
                            if (exe.Os == "win32")
                            {
                                winGames.Add(exe.Name);
                            }
                        }

                        details.Append("Executable paths:\n");
                        foreach (String exe in winGames)
                        {
                            details.Append($" - {exe}\n");
                        }
                        detailsMode = winGames.Count == 0 ? "no-win32-executables" : "executable-list";
                    }
                    // -----------------------------------------------------------------------

                    w.WriteString("detailsText", details.ToString());
                    w.WriteString("detailsMode", detailsMode);
                    Bump(detailsModeCounts, detailsMode);
                    w.WriteNumber("win32ExeCount", winGames.Count);
                    w.WriteStartArray("win32Exes");
                    foreach (var e in winGames) w.WriteStringValue(e);
                    w.WriteEndArray();

                    // ---------- startButton_Click path logic, verbatim (337-413) -----------
                    string status;
                    string? selectedExe = null;
                    string? fullDir = null;
                    string? exePath = null;
                    string? fullGamePathOut = null;
                    string? fullExePathOut = null;
                    string? safeGameDir = null;

                    if (selectedGame.Executables == null || selectedGame.Executables.Count == 0)
                    {
                        status = "reject:no-executable-list";
                    }
                    else if (winGames.Count == 0)
                    {
                        status = "reject:no-windows-executable";
                    }
                    else
                    {
                        string[] disallowedChars = new string[] { "<", ">", "\"", "\\", "|", "*", "?", "~" };

                        string? pathGame = null;
                        foreach (String exe in winGames)
                        {
                            bool isInvalid = exe.Any(c => disallowedChars.Contains(c.ToString()));
                            bool hasPathUp = exe.Contains("..");
                            if (!isInvalid && !hasPathUp)
                            {
                                pathGame = exe;
                                break;
                            }
                        }

                        if (pathGame == null)
                        {
                            status = "reject:no-valid-executable-path";
                        }
                        else
                        {
                            selectedExe = pathGame;

                            string[] splitPath = pathGame.Split("/");
                            string full_dir = Path.Combine(gamePath, string.Join("\\", splitPath.Take(splitPath.Length - 1).ToArray()));
                            string exe_path = Path.Combine(full_dir, splitPath.Last());

                            string fullGamePath = Path.GetFullPath(gamePath);
                            string fullExePath = Path.GetFullPath(exe_path);

                            if (!fullGamePath.EndsWith(Path.DirectorySeparatorChar))
                                fullGamePath += Path.DirectorySeparatorChar;

                            fullDir = full_dir;
                            exePath = exe_path;
                            fullGamePathOut = fullGamePath;
                            fullExePathOut = fullExePath;

                            if (!fullExePath.StartsWith(fullGamePath, StringComparison.OrdinalIgnoreCase))
                            {
                                status = "reject:blocked-unsafe-path";
                            }
                            else
                            {
                                string? safeGameDirTmp = Path.GetDirectoryName(fullExePath);
                                safeGameDir = safeGameDirTmp;
                                if (safeGameDirTmp == null)
                                {
                                    status = "reject:no-safe-game-dir";
                                }
                                else
                                {
                                    // remaining steps (Directory.CreateDirectory / File.Copy /
                                    // Process.Start) are side effects and are NOT executed.
                                    status = "ok";
                                }
                            }
                        }
                    }
                    // -----------------------------------------------------------------------

                    w.WriteString("startStatus", status);
                    Bump(statusCounts, status);
                    if (selectedExe != null) w.WriteString("selectedExe", selectedExe);
                    else w.WriteNull("selectedExe");
                    if (fullDir != null) w.WriteString("fullDir", fullDir); else w.WriteNull("fullDir");
                    if (exePath != null) w.WriteString("exePath", exePath); else w.WriteNull("exePath");
                    if (fullGamePathOut != null) w.WriteString("fullGamePath", fullGamePathOut); else w.WriteNull("fullGamePath");
                    if (fullExePathOut != null) w.WriteString("fullExePath", fullExePathOut); else w.WriteNull("fullExePath");
                    if (safeGameDir != null) w.WriteString("safeGameDir", safeGameDir); else w.WriteNull("safeGameDir");

                    w.WriteEndObject();
                }
                w.WriteEndArray();
                w.WriteEndObject();
            });

            // =========================== 4b. synthetic fixtures ============================
            // The real snapshot never reaches "reject:blocked-unsafe-path", so cover it here.
            var fixtures = new (string name, string[] exes)[]
            {
                ("simple",            new[] { "overwatch.exe" }),
                ("subdir",            new[] { "sub/dir/game.exe" }),
                ("deep-subdir",       new[] { "a/b/c/d/game.exe" }),
                ("rooted-drive",      new[] { "C:/Windows/System32/calc.exe" }),
                ("rooted-slash",      new[] { "/abs/game.exe" }),
                ("unc",               new[] { "\\\\server\\share\\game.exe" }),
                ("unc-forward",       new[] { "//server/share/game.exe" }),
                ("backslash",         new[] { "sub\\game.exe" }),
                ("tilde-in-dir",      new[] { "dokapon ~sword of fury~/game.exe" }),
                ("tilde-in-file",     new[] { "sub/game~1.exe" }),
                ("dotdot-in-dir",     new[] { "../escape.exe" }),
                ("dotdot-mid",        new[] { "a/../../b/x.exe" }),
                ("dotdot-in-name",    new[] { "sub/missed messages..exe" }),
                ("pipe",              new[] { "a|b/x.exe" }),
                ("quote",             new[] { "a\"b/x.exe" }),
                ("star",              new[] { "a*b/x.exe" }),
                ("question",          new[] { "a?b/x.exe" }),
                ("angle",             new[] { "<a>/x.exe" }),
                ("trailing-slash",    new[] { "sub/" }),
                ("empty-name",        new[] { "" }),
                ("drive-relative",    new[] { "c:game.exe" }),
                ("first-invalid-second-valid", new[] { "bad~name/x.exe", "good/y.exe" }),
                ("all-invalid",       new[] { "bad~1/x.exe", "bad~2/y.exe" }),
                ("darwin-only",       new[] { "Game.app" }),
            };
            // escape the above readability-only tuples into Discord-executable shape
            var fixtureGames = new List<DiscordDetectableApplication>();
            foreach (var (fname, fexes) in fixtures)
            {
                var g = new DiscordDetectableApplication { Id = "fixture-" + fname, Name = fname };
                foreach (string e in fexes)
                    g.Executables.Add(new DiscordExecutable { Name = e, Os = fname == "darwin-only" ? "darwin" : "win32" });
                fixtureGames.Add(g);
            }

            Write(outDir, "golden_fixtures.json", w =>
            {
                w.WriteStartObject();
                w.WriteString("note", "synthetic cases exercising startButton_Click path validation; same verbatim code as in golden_games.json");
                w.WriteString("gamePath", gamePath);
                w.WriteStartArray("fixtures");
                foreach (var game in fixtureGames)
                {
                    w.WriteStartObject();
                    w.WriteString("id", game.Id);
                    w.WriteString("name", game.Name);
                    w.WriteStartArray("exes");
                    foreach (var e in game.Executables) w.WriteStringValue(e.Name);
                    w.WriteEndArray();

                    var winGames2 = new List<String>();
                    string status;
                    string? pathGame2 = null, fullDir2 = null, exePath2 = null, fullExe2 = null, safeDir2 = null;

                    if (game.Executables == null || game.Executables.Count == 0)
                    {
                        status = "reject:no-executable-list";
                    }
                    else
                    {
                        foreach (DiscordExecutable exe in game.Executables)
                            if (exe.Os == "win32") winGames2.Add(exe.Name);

                        if (winGames2.Count == 0) status = "reject:no-windows-executable";
                        else
                        {
                            string[] disallowedChars = new string[] { "<", ">", "\"", "\\", "|", "*", "?", "~" };
                            foreach (String exe in winGames2)
                            {
                                bool isInvalid = exe.Any(c => disallowedChars.Contains(c.ToString()));
                                bool hasPathUp = exe.Contains("..");
                                if (!isInvalid && !hasPathUp) { pathGame2 = exe; break; }
                            }

                            if (pathGame2 == null) status = "reject:no-valid-executable-path";
                            else
                            {
                                string[] splitPath = pathGame2.Split("/");
                                string full_dir = Path.Combine(gamePath, string.Join("\\", splitPath.Take(splitPath.Length - 1).ToArray()));
                                string exe_path = Path.Combine(full_dir, splitPath.Last());

                                string fullGamePath = Path.GetFullPath(gamePath);
                                string fullExePath = Path.GetFullPath(exe_path);
                                if (!fullGamePath.EndsWith(Path.DirectorySeparatorChar))
                                    fullGamePath += Path.DirectorySeparatorChar;

                                fullDir2 = full_dir; exePath2 = exe_path; fullExe2 = fullExePath;

                                if (!fullExePath.StartsWith(fullGamePath, StringComparison.OrdinalIgnoreCase))
                                    status = "reject:blocked-unsafe-path";
                                else
                                {
                                    safeDir2 = Path.GetDirectoryName(fullExePath);
                                    status = safeDir2 == null ? "reject:no-safe-game-dir" : "ok";
                                }
                            }
                        }
                    }

                    w.WriteString("selectedExe", pathGame2);
                    w.WriteString("splitParts", pathGame2 == null ? "" : string.Join(" | ", pathGame2.Split("/")));
                    w.WriteString("fullDir", fullDir2);
                    w.WriteString("exePath", exePath2);
                    w.WriteString("fullExePath", fullExe2);
                    w.WriteString("safeGameDir", safeDir2);
                    w.WriteString("status", status);
                    w.WriteEndObject();
                }
                w.WriteEndArray();
                w.WriteEndObject();
            });

            // =========================== 5. elapsed formatting =============================            // Form1.cs:91 -> elapsed.ToString(@"hh\:mm\:ss")
            double[] samples = new double[] { 0, 59, 60, 3599, 3600, 86399, 86400, 90061, 172800, 176400, 360000 };
            Write(outDir, "golden_elapsed.json", w =>
            {
                w.WriteStartObject();
                w.WriteString("format", @"hh\:mm\:ss");
                w.WriteString("note", "hh is the HOURS COMPONENT of the TimeSpan (0-23), it wraps every 24h");
                w.WriteStartArray("samples");
                foreach (double s in samples)
                {
                    TimeSpan elapsed = TimeSpan.FromSeconds(s);
                    w.WriteStartObject();
                    w.WriteNumber("seconds", s);
                    w.WriteString("timeSpan", elapsed.ToString());
                    w.WriteString("formatted", elapsed.ToString(@"hh\:mm\:ss"));
                    w.WriteEndObject();
                }
                w.WriteEndArray();
                w.WriteEndObject();
            });

            // =========================== meta =============================================
            Write(outDir, "golden_meta.json", w =>
            {
                w.WriteStartObject();
                w.WriteString("generatedUtc", DateTime.UtcNow.ToString("O", CultureInfo.InvariantCulture));
                w.WriteString("culture", CultureInfo.CurrentCulture.Name);
                w.WriteString("compareInfoName", CultureInfo.CurrentCulture.CompareInfo.Name);
                w.WriteString("sortVersionFullVersion", CultureInfo.CurrentCulture.CompareInfo.Version.FullVersion.ToString("N"));
                w.WriteString("sortVersionId", CultureInfo.CurrentCulture.CompareInfo.Version.SortId.ToString("N"));
                w.WriteString("framework", System.Runtime.InteropServices.RuntimeInformation.FrameworkDescription);
                w.WriteString("osVersion", Environment.OSVersion.ToString());
                w.WriteString("dotnet", Environment.Version.ToString());
                w.WriteNumber("apiGameCount", games.Count);
                w.WriteNumber("loadedGameCount", allGames.Count);
                w.WriteNumber("droppedNoExecutables", games.Count - allGames.Count);
                w.WriteString("snapshotSha256", Sha256File(snapshotPath));
                w.WriteStartObject("sortDivergence");
                w.WriteNumber("positionsDifferingVsOrdinal", posDiffOrdinal);
                w.WriteNumber("adjacentPairsDifferingVsOrdinal", pairsDifferOrdinal);
                w.WriteStartArray("examples");
                foreach (var e in ordinalDivergenceExamples) JsonSerializer.Serialize(w, e);
                w.WriteEndArray();
                w.WriteNumber("positionsDifferingVsOrdinalIgnoreCase", posDiffOrdinalIC);
                w.WriteNumber("adjacentPairsDifferingVsOrdinalIgnoreCase", pairsDifferOrdinalIC);
                w.WriteStartArray("examplesOrdinalIgnoreCase");
                foreach (var e in ordinalIcDivergenceExamples) JsonSerializer.Serialize(w, e);
                w.WriteEndArray();
                w.WriteEndObject();
                w.WriteStartObject("statusCounts");
                foreach (var kv in statusCounts.OrderBy(k => k.Key)) w.WriteNumber(kv.Key, kv.Value);
                w.WriteEndObject();
                w.WriteStartObject("detailsModeCounts");
                foreach (var kv in detailsModeCounts.OrderBy(k => k.Key)) w.WriteNumber(kv.Key, kv.Value);
                w.WriteEndObject();
                w.WriteEndObject();
            });

            Console.WriteLine($"loaded={allGames.Count} api={games.Count} posDiffVsOrdinal={posDiffOrdinal} pairDiffVsOrdinal={pairsDifferOrdinal}");
        }

        static void Bump(Dictionary<string, int> d, string key)
        {
            d[key] = d.TryGetValue(key, out int v) ? v + 1 : 1;
        }

        static string Sha256File(string path)
        {
            using var fs = File.OpenRead(path);
            byte[] h = SHA256.HashData(fs);
            return Convert.ToHexString(h).ToLowerInvariant();
        }

        static void Write(string outDir, string name, Action<Utf8JsonWriter> body)
        {
            using var fs = File.Create(Path.Combine(outDir, name));
            using var w = new Utf8JsonWriter(fs, new JsonWriterOptions
            {
                Indented = true,
                Encoder = System.Text.Encodings.Web.JavaScriptEncoder.UnsafeRelaxedJsonEscaping
            });
            body(w);
            w.Flush();
        }
    }
}
