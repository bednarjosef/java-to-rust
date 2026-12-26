package app;

import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.StringReader;
import java.io.StringWriter;
import java.nio.charset.StandardCharsets;
import java.util.List;
import org.apache.commons.io.EndianUtils;
import org.apache.commons.io.FilenameUtils;
import org.apache.commons.io.HexDump;
import org.apache.commons.io.IOUtils;
import org.apache.commons.io.LineIterator;
import org.apache.commons.io.input.BOMInputStream;
import org.apache.commons.io.input.BoundedInputStream;
import org.apache.commons.io.input.CharSequenceReader;
import org.apache.commons.io.input.SwappedDataInputStream;
import org.apache.commons.io.input.TeeInputStream;
import org.apache.commons.io.output.ByteArrayOutputStream;
import org.apache.commons.io.output.NullOutputStream;
import org.apache.commons.io.output.StringBuilderWriter;
import org.apache.commons.io.output.TeeOutputStream;

/** Streams, names of files, and lines of text. */
public class Main {
    static void names() {
        for (String path : new String[] {"/srv/./docs/../notes.tar.gz", "C:\\temp\\file.txt", "~/a//b/", "../up.md", "plain"}) {
            System.out.println(path + ": " + FilenameUtils.normalize(path, true) + " | " + FilenameUtils.getName(path) + " | " + FilenameUtils.getBaseName(path)
                + " | " + FilenameUtils.getExtension(path) + " | " + FilenameUtils.getPrefix(path) + " | " + FilenameUtils.getPath(path));
        }
        System.out.println(FilenameUtils.wildcardMatch("report-2024.txt", "report-????.*") + " " + FilenameUtils.wildcardMatch("report.txt", "*.csv")
            + " " + FilenameUtils.isExtension("a.txt", "txt", "md") + " " + FilenameUtils.concat("/foo/bar", "../baz") + " " + FilenameUtils.removeExtension("x.y.z")
            + " " + FilenameUtils.equalsNormalized("/a/b/../c", "/a/c") + " " + FilenameUtils.separatorsToWindows("a/b"));
    }

    public static void main(String[] args) throws IOException {
        names();
        byte[] data = "first line\nsecond line\r\n\nlast \u20ac line".getBytes(StandardCharsets.UTF_8);
        String text = IOUtils.toString(new ByteArrayInputStream(data), StandardCharsets.UTF_8);
        System.out.println(text.length() + " " + data.length);
        List<String> lines = IOUtils.readLines(new StringReader(text));
        System.out.println(lines);
        LineIterator each = IOUtils.lineIterator(new StringReader(text));
        int number = 0;
        while (each.hasNext()) {
            System.out.println(++number + ": " + each.next());
        }
        each.close();

        ByteArrayOutputStream out = new ByteArrayOutputStream();
        ByteArrayOutputStream copy = new ByteArrayOutputStream(4);
        try (InputStream in = new TeeInputStream(BoundedInputStream.builder().setInputStream(new ByteArrayInputStream(data)).setMaxCount(12).get(), copy)) {
            System.out.println("copied " + IOUtils.copy(in, out));
        }
        System.out.println(out.toString(StandardCharsets.UTF_8).replace('\n', '/') + " " + copy.size() + " " + IOUtils.contentEquals(new ByteArrayInputStream(out.toByteArray()), new ByteArrayInputStream(copy.toByteArray())));

        byte[] withBom = {(byte) 0xEF, (byte) 0xBB, (byte) 0xBF, 'h', 'i'};
        BOMInputStream bom = BOMInputStream.builder().setInputStream(new ByteArrayInputStream(withBom)).get();
        System.out.println(bom.hasBOM() + " " + bom.getBOMCharsetName() + " " + IOUtils.toString(bom, StandardCharsets.UTF_8));

        ByteArrayOutputStream numbers = new ByteArrayOutputStream();
        EndianUtils.writeSwappedInteger(numbers, 0x01020304);
        EndianUtils.writeSwappedShort(numbers, (short) 513);
        EndianUtils.writeSwappedDouble(numbers, 2.5);
        SwappedDataInputStream swapped = new SwappedDataInputStream(new ByteArrayInputStream(numbers.toByteArray()));
        System.out.println(swapped.readInt() + " " + swapped.readShort() + " " + swapped.readDouble() + " " + EndianUtils.swapInteger(1));

        StringBuilder dump = new StringBuilder();
        HexDump.dump(data, 0, dump, 0, 24);
        System.out.print(dump);

        StringBuilderWriter writer = new StringBuilderWriter();
        IOUtils.copy(new CharSequenceReader("characters"), writer);
        IOUtils.write(" and more", writer);
        System.out.println(writer);
        StringWriter lineWriter = new StringWriter();
        IOUtils.writeLines(List.of(1, "two", 3.5), "; ", lineWriter);
        System.out.println(lineWriter);
        ByteArrayOutputStream left = new ByteArrayOutputStream();
        try (TeeOutputStream tee = new TeeOutputStream(left, NullOutputStream.INSTANCE)) {
            tee.write(65);
            tee.write(new byte[] {66, 67, 68}, 1, 2);
        }
        System.out.println(left.toString(StandardCharsets.US_ASCII) + " " + IOUtils.toByteArray(new ByteArrayInputStream(data), 5).length);
        try {
            IOUtils.readFully(new ByteArrayInputStream(new byte[3]), new byte[5]);
        } catch (IOException e) {
            System.out.println(e.getMessage());
        }
    }
}
