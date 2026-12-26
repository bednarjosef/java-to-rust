import java.io.BufferedReader;
import java.io.ByteArrayInputStream;
import java.io.FileReader;
import java.io.IOException;
import java.io.InputStream;
import java.nio.file.Files;
import java.nio.file.Path;

/** Reads packets, each after its length, from files and from memory. */
public class BytesOfFiles {
    private final InputStream in;
    private int read;

    BytesOfFiles(InputStream in) {
        this.in = in;
    }

    /** The next packet, or null at the end. */
    byte[] next() throws IOException {
        int n = in.read();
        if (n < 0) {
            return null;
        }
        byte[] out = new byte[n];
        read += in.read(out, 0, n) + 1;
        return out;
    }

    static String all(InputStream in) throws IOException {
        BytesOfFiles packets = new BytesOfFiles(in);
        StringBuilder out = new StringBuilder();
        for (byte[] p = packets.next(); p != null; p = packets.next()) {
            int sum = 0;
            for (byte b : p) {
                sum += b & 0xff;
            }
            out.append(p.length).append(':').append(sum).append(' ');
        }
        return out + "(" + packets.read + ")";
    }

    public static void main(String[] args) throws IOException {
        Path file = Files.createTempFile("packets", ".bin");
        Files.write(file, new byte[] {3, 1, 2, 3, 0, 2, (byte) 200, 100});
        try (InputStream in = Files.newInputStream(file)) {
            System.out.println(all(in));
        }
        System.out.println(all(new ByteArrayInputStream(new byte[] {1, 9})));
        Files.writeString(file, "first\nsecond\n\nlast");
        try (BufferedReader in = Files.newBufferedReader(file)) {
            int c = in.read();
            System.out.println((char) c + in.readLine() + "/" + in.readLine());
        }
        int lines = 0;
        try (BufferedReader in = new BufferedReader(new FileReader(file.toFile()))) {
            while (in.readLine() != null) {
                lines++;
            }
        }
        System.out.println(lines);
        Files.delete(file);
    }
}
