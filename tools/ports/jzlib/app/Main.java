package app;

import com.jcraft.jzlib.Adler32;
import com.jcraft.jzlib.CRC32;
import com.jcraft.jzlib.Deflater;
import com.jcraft.jzlib.GZIPException;
import com.jcraft.jzlib.Inflater;
import com.jcraft.jzlib.JZlib;
import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import com.jcraft.jzlib.DeflaterOutputStream;
import com.jcraft.jzlib.InflaterInputStream;

/** Compresses texts at several levels, and gets them back. */
public class Main {
    private static byte[] deflate(byte[] data, int level) throws GZIPException {
        Deflater deflater = new Deflater(level);
        byte[] out = new byte[data.length * 2 + 100];
        deflater.setInput(data);
        deflater.setOutput(out);
        int status = deflater.deflate(JZlib.Z_FINISH);
        if (status != JZlib.Z_STREAM_END) {
            throw new IllegalStateException("deflate: " + status);
        }
        deflater.end();
        byte[] result = new byte[(int) deflater.total_out];
        System.arraycopy(out, 0, result, 0, result.length);
        return result;
    }

    private static byte[] inflate(byte[] data, int length, int step) throws GZIPException {
        Inflater inflater = new Inflater();
        byte[] out = new byte[length];
        inflater.setInput(data);
        inflater.setOutput(out);
        int status = JZlib.Z_OK;
        while (status == JZlib.Z_OK) {
            inflater.avail_out = Math.min(step, length - (int) inflater.total_out);
            status = inflater.inflate(JZlib.Z_NO_FLUSH);
        }
        if (status != JZlib.Z_STREAM_END) {
            throw new IllegalStateException("inflate: " + status + " " + inflater.msg);
        }
        return out;
    }

    private static byte[] text(int words) {
        String[] some = {"the", "quick", "brown", "fox", "jumps", "over", "lazy", "dog", "and", "runs"};
        StringBuilder out = new StringBuilder();
        long seed = 42;
        for (int i = 0; i < words; i++) {
            seed = (seed * 1103515245L + 12345) & 0x7fffffff;
            out.append(some[(int) (seed >> 8) % some.length]).append(i % 11 == 10 ? '\n' : ' ');
        }
        return out.toString().getBytes(StandardCharsets.US_ASCII);
    }

    public static void main(String[] args) throws IOException {
        for (int words : new int[] {0, 1, 50, 5000}) {
            byte[] data = text(words);
            Adler32 adler = new Adler32();
            adler.update(data, 0, data.length);
            CRC32 crc = new CRC32();
            crc.update(data, 0, data.length);
            System.out.println(words + " words, " + data.length + " bytes, adler " + Long.toHexString(adler.getValue()) + ", crc " + Long.toHexString(crc.getValue()));
            for (int level : new int[] {0, 1, 4, 6, 9}) {
                byte[] small = deflate(data, level);
                byte[] back = inflate(small, data.length, 1000);
                long sum = 0;
                for (byte b : small) {
                    sum = sum * 31 + b;
                }
                System.out.println("  level " + level + ": " + small.length + " " + sum + " " + java.util.Arrays.equals(data, back));
            }
        }
        ByteArrayOutputStream packed = new ByteArrayOutputStream();
        DeflaterOutputStream out = new DeflaterOutputStream(packed);
        for (int i = 0; i < 100; i++) {
            out.write(("line " + i * i + "\n").getBytes(StandardCharsets.US_ASCII));
        }
        out.close();
        InputStream in = new InflaterInputStream(new ByteArrayInputStream(packed.toByteArray()));
        ByteArrayOutputStream back = new ByteArrayOutputStream();
        byte[] buffer = new byte[64];
        int n;
        while ((n = in.read(buffer)) > 0) {
            back.write(buffer, 0, n);
        }
        System.out.println(packed.size() + " -> " + back.size() + " " + back.toString().substring(0, 20).replace('\n', '/'));
        byte[] broken = deflate(text(50), 6);
        broken[10] ^= 0x55;
        try {
            inflate(broken, 1000, 100);
            System.out.println("not noticed");
        } catch (IllegalStateException e) {
            System.out.println(e.getMessage());
        }
    }
}
