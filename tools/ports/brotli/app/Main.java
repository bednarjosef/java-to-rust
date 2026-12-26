package app;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import org.brotli.dec.BrotliInputStream;

/** Unpacks texts that were packed at three levels. */
public class Main {
    private static final String[] PACKED = {
        "1bad0288ac126c9b04e74f693689031a96137f844a6f1faad4611d86f64627c9ccd84aa4ac41cef0f43488cb5c5ed0c181c305ee0f24c09a5202502956e0216bf155543433a5e1e444a90c1ee09e4f36631ec79b9c36614bf4e0d812b4811b152d00",
        "1bad0200041edc7da46fcd0ba42514c8fdef032de17472c0fe6ead442279ac614e2904ceb192446790f7976d13cc5bfcbe3c337979e9af693d58eeb4ffc0388ceeff884b2331c0155c32564866a9a90edf140133e4b9896da48b13a696b316ad62771b",
        "8b56010080aaaaaaeaff746530b8bb1f2ee67639f9e122662a6a266eaa22eaaaa2e6cbf16697b3b9c1d5e01426380e80e380e36030ec103d470db7cf8df1eeb2ec98ab7d14d1be78f55c1aece00adf1889fe3f045b6f28a0ba648645cba6b095c4200d88b368b49ac9c514345b7743ad6348cdac3e12cffdb818831c5812b5f6186898aed3af73bc0739a601"
    };

    private static byte[] bytes(String hex) {
        byte[] out = new byte[hex.length() / 2];
        for (int i = 0; i < out.length; i++) {
            out[i] = (byte) Integer.parseInt(hex.substring(2 * i, 2 * i + 2), 16);
        }
        return out;
    }

    private static byte[] unpacked(byte[] packed) throws IOException {
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        BrotliInputStream in = new BrotliInputStream(new ByteArrayInputStream(packed));
        byte[] buffer = new byte[100];
        int n;
        while ((n = in.read(buffer)) != -1) {
            out.write(buffer, 0, n);
        }
        in.close();
        return out.toByteArray();
    }

    public static void main(String[] args) throws IOException {
        for (String hex : PACKED) {
            byte[] packed = bytes(hex);
            byte[] plain = unpacked(packed);
            String text = new String(plain, StandardCharsets.UTF_8);
            int sum = 0;
            for (byte b : plain) {
                sum = sum * 31 + (b & 0xff);
            }
            System.out.println(packed.length + " -> " + plain.length + " " + sum + " " + text.substring(0, 44) + ".." + text.substring(text.length() - 24));
        }
        try {
            byte[] broken = bytes(PACKED[0]);
            broken[7] ^= 0x55;
            System.out.println(unpacked(broken).length);
        } catch (IOException e) {
            System.out.println("broken: " + e.getMessage());
        }
    }
}
