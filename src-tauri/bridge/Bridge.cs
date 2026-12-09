using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using GameRes;
using Newtonsoft.Json;
using Newtonsoft.Json.Linq;

namespace MascotMaker
{
    static class Bridge
    {
        const string DefaultScheme = "*default*";
        static readonly string[] KeptAudio = { "ogg", "mp3", "wav" };
        static readonly string[] BgiArchives = { "BGI", "BURIKO ARC" };
        const int HeadSize = 0x40;
        const int DscSamples = 8;
        const long DscBudgetMs = 20000;

        static readonly Dictionary<int, ArcFile> Archives = new Dictionary<int, ArcFile>();
        static int s_next = 1;
        static string s_scheme;
        static JObject s_need;

        [STAThread]
        static int Main()
        {
            var utf8 = new UTF8Encoding(false);
            var input = new StreamReader(Console.OpenStandardInput(), utf8);
            var output = new StreamWriter(Console.OpenStandardOutput(), utf8);
            output.AutoFlush = true;
            Console.SetOut(TextWriter.Null);
            Console.SetError(TextWriter.Null);

            LoadScheme();
            FormatCatalog.Instance.ParametersRequest += OnParameters;
            output.WriteLine(new JObject { { "ready", true }, { "formats", FormatCatalog.Instance.ArcFormats.Count() } }.ToString(Formatting.None));

            string line;
            while ((line = input.ReadLine()) != null)
            {
                JObject reply;
                JToken seq = null;
                try
                {
                    var request = JObject.Parse(line);
                    seq = request["seq"];
                    reply = Handle(request);
                }
                catch (Exception error)
                {
                    reply = Fail(Describe(error));
                }
                if (seq != null)
                {
                    reply["seq"] = seq;
                }
                output.WriteLine(reply.ToString(Formatting.None));
            }
            return 0;
        }

        static void LoadScheme()
        {
            var file = Path.Combine(FormatCatalog.Instance.DataDirectory, "Formats.dat");
            try
            {
                using (var stream = File.OpenRead(file))
                {
                    FormatCatalog.Instance.DeserializeScheme(stream);
                }
            }
            catch (Exception)
            {
            }
        }

        static string Describe(Exception error)
        {
            while (error.InnerException != null && (error is System.Reflection.TargetInvocationException || error is AggregateException))
            {
                error = error.InnerException;
            }
            return error.Message;
        }

        static JObject Fail(string message)
        {
            return new JObject { { "error", message } };
        }

        static JObject Handle(JObject request)
        {
            var cmd = (string)request["cmd"];
            switch (cmd)
            {
                case "open":
                    return Open((string)request["path"], (string)request["scheme"]);
                case "close":
                    return Close((int)request["arc"]);
                case "image":
                    return Image(request);
                case "audio":
                    return Audio(request);
                case "raw":
                    return Raw(request);
                case "ps2":
                    return Ps2(request);
                case "ping":
                    return new JObject { { "ok", true } };
                default:
                    return Fail("Unknown command " + cmd);
            }
        }

        static JObject Open(string path, string scheme)
        {
            s_scheme = scheme;
            s_need = null;
            FormatCatalog.Instance.LastError = null;
            ArcFile arc;
            try
            {
                arc = ArcFile.TryOpen(path);
            }
            finally
            {
                s_scheme = null;
            }
            if (arc == null)
            {
                if (s_need != null)
                {
                    return s_need;
                }
                var last = FormatCatalog.Instance.LastError;
                return new JObject { { "unknown", true }, { "detail", last != null ? Describe(last) : "" } };
            }
            Classify(arc);
            int id = s_next++;
            Archives[id] = arc;
            var entries = new JArray();
            foreach (var entry in arc.Dir)
            {
                entries.Add(new JArray(entry.Name, SizeOf(entry), entry.Type ?? ""));
            }
            return new JObject { { "arc", id }, { "format", arc.Tag }, { "description", arc.Description }, { "entries", entries } };
        }

        static bool IsBgi(ArcFile arc)
        {
            return BgiArchives.Contains(arc.Tag);
        }

        static bool Starts(byte[] head, int at, string text)
        {
            if (head.Length < at + text.Length)
            {
                return false;
            }
            for (int i = 0; i < text.Length; i++)
            {
                if (head[at + i] != text[i])
                {
                    return false;
                }
            }
            return true;
        }

        static bool IsRawBgiImage(byte[] head, long size)
        {
            if (head.Length < 16)
            {
                return false;
            }
            int width = BitConverter.ToInt16(head, 0);
            int height = BitConverter.ToInt16(head, 2);
            int bpp = BitConverter.ToInt16(head, 4);
            int flag = BitConverter.ToInt16(head, 6);
            if (width <= 0 || height <= 0 || (bpp != 8 && bpp != 24 && bpp != 32) || (flag != 0 && flag != 1))
            {
                return false;
            }
            if (BitConverter.ToInt64(head, 8) != 0)
            {
                return false;
            }
            return flag != 0 || size >= 16L + (long)width * height * (bpp / 8);
        }

        static string Sniff(byte[] head, long size, bool bgi)
        {
            if (head.Length >= 4)
            {
                uint signature = BitConverter.ToUInt32(head, 0);
                if (signature != 0)
                {
                    var known = GameRes.Formats.AutoEntry.DetectFileType(signature);
                    if (known != null && !string.IsNullOrEmpty(known.Type))
                    {
                        return known.Type;
                    }
                }
            }
            if (Starts(head, 0, "CompressedBG") || Starts(head, 0, "BSE 1."))
            {
                return "image";
            }
            if (Starts(head, 4, "bw  ") || Starts(head, 4, "hw  "))
            {
                return "audio";
            }
            if (Starts(head, 0, "BurikoCompiledScriptVer"))
            {
                return "script";
            }
            if (bgi && IsRawBgiImage(head, size))
            {
                return "image";
            }
            return null;
        }

        static byte[] RawHead(ArcFile arc, Entry entry)
        {
            long length = Math.Min(entry.Size, HeadSize);
            if (length <= 0 || entry.Offset < 0 || entry.Offset + length > arc.File.MaxOffset)
            {
                return new byte[0];
            }
            return arc.File.View.ReadBytes(entry.Offset, (uint)length);
        }

        static byte[] OpenedHead(ArcFile arc, Entry entry)
        {
            using (var input = arc.OpenEntry(entry))
            {
                var head = new byte[HeadSize];
                int read = 0;
                while (read < head.Length)
                {
                    int got = input.Read(head, read, head.Length - read);
                    if (got <= 0)
                    {
                        break;
                    }
                    read += got;
                }
                Array.Resize(ref head, read);
                return head;
            }
        }

        static long SizeOf(Entry entry)
        {
            var packed = entry as PackedEntry;
            return packed != null && packed.UnpackedSize != 0 ? packed.UnpackedSize : entry.Size;
        }

        static void Classify(ArcFile arc)
        {
            bool bgi = IsBgi(arc);
            var compressed = new List<Entry>();
            foreach (var entry in arc.Dir)
            {
                try
                {
                    if (!string.IsNullOrEmpty(entry.Type) || Path.HasExtension(entry.Name))
                    {
                        continue;
                    }
                    var head = RawHead(arc, entry);
                    var packed = entry as PackedEntry;
                    if (bgi && packed != null && entry.Size > 0x220 && Starts(head, 0, "DSC FORMAT 1.00\0"))
                    {
                        packed.IsPacked = true;
                        packed.UnpackedSize = BitConverter.ToUInt32(head, 0x14);
                        compressed.Add(entry);
                        continue;
                    }
                    entry.Type = Sniff(head, entry.Size, bgi) ?? "";
                }
                catch (Exception)
                {
                }
            }
            ClassifyCompressed(arc, compressed);
        }

        static string Unpacked(ArcFile arc, Entry entry)
        {
            try
            {
                return Sniff(OpenedHead(arc, entry), SizeOf(entry), true);
            }
            catch (Exception)
            {
                return null;
            }
        }

        static void ClassifyCompressed(ArcFile arc, List<Entry> compressed)
        {
            if (compressed.Count == 0)
            {
                return;
            }
            int samples = Math.Min(DscSamples, compressed.Count);
            var seen = new HashSet<string>();
            for (int i = 0; i < samples; i++)
            {
                var entry = compressed[(int)((long)i * compressed.Count / samples)];
                entry.Type = Unpacked(arc, entry) ?? "";
                seen.Add(entry.Type);
            }
            if (seen.Count == 1 && seen.First() != "")
            {
                var type = seen.First();
                foreach (var entry in compressed)
                {
                    entry.Type = type;
                }
                return;
            }
            var clock = Stopwatch.StartNew();
            foreach (var entry in compressed)
            {
                if (clock.ElapsedMilliseconds > DscBudgetMs)
                {
                    break;
                }
                if (string.IsNullOrEmpty(entry.Type))
                {
                    entry.Type = Unpacked(arc, entry) ?? "";
                }
            }
        }

        static JObject Close(int id)
        {
            ArcFile arc;
            if (Archives.TryGetValue(id, out arc))
            {
                Archives.Remove(id);
                arc.Dispose();
            }
            return new JObject { { "ok", true } };
        }

        static void OnParameters(object sender, ParametersRequestEventArgs args)
        {
            var format = sender as IResource;
            object widget = null;
            if (format != null)
            {
                try
                {
                    widget = format.GetAccessWidget();
                }
                catch (Exception)
                {
                }
            }
            Flush();
            var combos = new List<ComboBox>();
            Collect(widget as DependencyObject, combos);
            var combo = combos.FirstOrDefault(c => c.Items.Count > 0);
            var choices = new JArray();
            if (combo != null)
            {
                foreach (var item in combo.Items)
                {
                    choices.Add(Label(item, combo.DisplayMemberPath));
                }
            }

            if (s_scheme != null && format != null)
            {
                if (combo != null && s_scheme != DefaultScheme)
                {
                    var picked = combo.Items.Cast<object>().FirstOrDefault(item => Label(item, combo.DisplayMemberPath) == s_scheme);
                    if (picked != null)
                    {
                        combo.SelectedItem = picked;
                        Flush();
                    }
                }
                args.Options = widget != null ? format.GetOptions(widget) : format.GetDefaultOptions();
                args.InputResult = true;
                return;
            }

            s_need = new JObject
            {
                { "need", "scheme" },
                { "format", format != null ? format.Tag : "" },
                { "notice", args.Notice ?? "" },
                { "choices", choices },
            };
            args.InputResult = false;
        }

        static void Flush()
        {
            try
            {
                Dispatcher.CurrentDispatcher.Invoke(new Action(() => { }), DispatcherPriority.ContextIdle);
            }
            catch (Exception)
            {
            }
        }

        static void Collect(DependencyObject node, List<ComboBox> found)
        {
            if (node == null)
            {
                return;
            }
            var combo = node as ComboBox;
            if (combo != null)
            {
                found.Add(combo);
            }
            foreach (var child in LogicalTreeHelper.GetChildren(node))
            {
                Collect(child as DependencyObject, found);
            }
        }

        static string Label(object item, string path)
        {
            if (item == null)
            {
                return "";
            }
            if (!string.IsNullOrEmpty(path))
            {
                var property = item.GetType().GetProperty(path);
                if (property != null)
                {
                    var value = property.GetValue(item, null);
                    return value != null ? value.ToString() : "";
                }
            }
            var key = item.GetType().GetProperty("Key");
            if (key != null)
            {
                var value = key.GetValue(item, null);
                return value != null ? value.ToString() : "";
            }
            return item.ToString();
        }

        static Entry Find(ArcFile arc, string name)
        {
            var entry = arc.Dir.FirstOrDefault(e => e.Name == name);
            if (entry == null)
            {
                throw new FileNotFoundException(name + " isn't in that archive.");
            }
            return entry;
        }

        static ArcFile ArchiveOf(JObject request)
        {
            ArcFile arc;
            if (!Archives.TryGetValue((int)request["arc"], out arc))
            {
                throw new InvalidOperationException("That archive is closed.");
            }
            return arc;
        }

        static IBinaryStream OpenInput(JObject request)
        {
            var file = (string)request["file"];
            if (file != null)
            {
                return BinaryStream.FromStream(File.OpenRead(file), file);
            }
            var arc = ArchiveOf(request);
            return arc.OpenBinaryEntry(Find(arc, (string)request["entry"]));
        }

        static JObject Image(JObject request)
        {
            var target = (string)request["out"];
            ImageData image;
            var file = (string)request["file"];
            if (file != null)
            {
                using (var input = BinaryStream.FromStream(File.OpenRead(file), file))
                {
                    image = ImageFormat.Read(input);
                }
            }
            else
            {
                var arc = ArchiveOf(request);
                var entry = Find(arc, (string)request["entry"]);
                image = IsBgi(arc) ? RawBgiImage(arc, entry) : null;
                if (image == null)
                {
                    using (var decoder = arc.OpenImage(entry))
                    {
                        image = decoder.Image;
                    }
                }
            }
            if (image == null)
            {
                return Fail("GARbro can't read that picture.");
            }
            BitmapSource bitmap = image.Bitmap;
            if (bitmap.Format != PixelFormats.Bgra32)
            {
                bitmap = new FormatConvertedBitmap(bitmap, PixelFormats.Bgra32, null, 0);
            }
            var encoder = new PngBitmapEncoder();
            encoder.Frames.Add(BitmapFrame.Create(bitmap));
            Directory.CreateDirectory(Path.GetDirectoryName(target));
            using (var output = File.Create(target))
            {
                encoder.Save(output);
            }
            return new JObject
            {
                { "file", target },
                { "width", bitmap.PixelWidth },
                { "height", bitmap.PixelHeight },
                { "x", image.OffsetX },
                { "y", image.OffsetY },
            };
        }

        static ImageData RawBgiImage(ArcFile arc, Entry entry)
        {
            var format = FormatCatalog.Instance.ImageFormats.FirstOrDefault(f => f.Tag == "BGI");
            if (format == null)
            {
                return null;
            }
            using (var input = arc.OpenBinaryEntry(entry))
            {
                var head = input.ReadBytes(16);
                if (!IsRawBgiImage(head, input.Length))
                {
                    return null;
                }
                input.Position = 0;
                var meta = format.ReadMetaData(input);
                if (meta == null)
                {
                    return null;
                }
                input.Position = 0;
                return format.Read(input, meta);
            }
        }

        static JObject Audio(JObject request)
        {
            var stem = (string)request["out"];
            Directory.CreateDirectory(Path.GetDirectoryName(stem));
            using (var input = OpenInput(request))
            {
                var sound = AudioFormat.Read(input);
                if (sound == null)
                {
                    return Fail("GARbro can't read that sound.");
                }
                using (sound)
                {
                    var format = (sound.SourceFormat ?? "").ToLowerInvariant();
                    string target;
                    if (KeptAudio.Contains(format))
                    {
                        target = stem + "." + format;
                        sound.Source.Position = 0;
                        using (var output = File.Create(target))
                        {
                            sound.Source.CopyTo(output);
                        }
                    }
                    else
                    {
                        target = stem + ".wav";
                        using (var output = File.Create(target))
                        {
                            AudioFormat.Wav.Write(sound, output);
                        }
                    }
                    return new JObject { { "file", target }, { "source", format } };
                }
            }
        }

        static JObject Ps2(JObject request)
        {
            var type = typeof(GameRes.Formats.AutoEntry).Assembly.GetType("GameRes.Formats.Purple.CpzOpener");
            var unpack = type == null ? null : type.GetMethod("UnpackPs2", System.Reflection.BindingFlags.Public | System.Reflection.BindingFlags.NonPublic | System.Reflection.BindingFlags.Static);
            if (unpack == null)
            {
                return Fail("This GARbro can't read CMVS scripts.");
            }
            var target = (string)request["out"];
            Directory.CreateDirectory(Path.GetDirectoryName(target));
            var output = (byte[])unpack.Invoke(null, new object[] { File.ReadAllBytes((string)request["in"]) });
            File.WriteAllBytes(target, output);
            return new JObject { { "file", target } };
        }

        static JObject Raw(JObject request)
        {
            var target = (string)request["out"];
            Directory.CreateDirectory(Path.GetDirectoryName(target));
            var arc = ArchiveOf(request);
            using (var input = arc.OpenEntry(Find(arc, (string)request["entry"])))
            using (var output = File.Create(target))
            {
                input.CopyTo(output);
            }
            return new JObject { { "file", target } };
        }
    }
}
