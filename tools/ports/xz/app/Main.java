package app;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import org.tukaani.xz.LZMA2Options;
import org.tukaani.xz.XZ;
import org.tukaani.xz.XZInputStream;
import org.tukaani.xz.XZOutputStream;

/** Packs texts into .xz and unpacks them. */
public class Main {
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

    private static byte[] pack(byte[] data, LZMA2Options options, int check) throws IOException {
        ByteArrayOutputStream packed = new ByteArrayOutputStream();
        XZOutputStream out = new XZOutputStream(packed, options, check);
        out.write(data);
        out.finish();
        return packed.toByteArray();
    }

    private static byte[] unpack(byte[] data) throws IOException {
        XZInputStream in = new XZInputStream(new ByteArrayInputStream(data));
        ByteArrayOutputStream back = new ByteArrayOutputStream();
        byte[] buffer = new byte[500];
        int n;
        while ((n = in.read(buffer)) != -1) {
            back.write(buffer, 0, n);
        }
        in.close();
        return back.toByteArray();
    }

    public static void main(String[] args) throws IOException {
        for (int words : new int[] {0, 20, 3000}) {
            byte[] data = text(words);
            for (int preset : new int[] {0, 6}) {
                LZMA2Options options = new LZMA2Options(preset);
                options.setDictSize(1 << 16);
                byte[] small = pack(data, options, preset == 0 ? XZ.CHECK_CRC32 : XZ.CHECK_SHA256);
                long sum = 0;
                for (byte b : small) {
                    sum = sum * 31 + b;
                }
                System.out.println(words + " words, " + data.length + " bytes, preset " + preset + ": " + small.length + " " + sum + " " + Arrays.equals(data, unpack(small)));
            }
        }
        byte[] broken = pack(text(100), new LZMA2Options(), XZ.CHECK_CRC64);
        broken[60] ^= 1;
        try {
            unpack(broken);
            System.out.println("not noticed");
        } catch (IOException e) {
            System.out.println(e.getClass().getSimpleName() + ": " + e.getMessage());
        }
        try {
            unpack(new byte[] {1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13});
        } catch (IOException e) {
            System.out.println(e.getClass().getSimpleName() + ": " + e.getMessage());
        }
    }
}
