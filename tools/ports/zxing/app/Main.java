package app;

import com.google.zxing.BinaryBitmap;
import com.google.zxing.EncodeHintType;
import com.google.zxing.RGBLuminanceSource;
import com.google.zxing.ReaderException;
import com.google.zxing.Result;
import com.google.zxing.WriterException;
import com.google.zxing.common.BitMatrix;
import com.google.zxing.common.HybridBinarizer;
import com.google.zxing.BarcodeFormat;
import com.google.zxing.qrcode.QRCodeReader;
import com.google.zxing.qrcode.QRCodeWriter;
import com.google.zxing.qrcode.decoder.ErrorCorrectionLevel;
import java.util.EnumMap;
import java.util.Map;

/** Writes QR codes, and reads them back from a picture. */
public class Main {
    private static int[] picture(BitMatrix matrix) {
        int width = matrix.getWidth();
        int height = matrix.getHeight();
        int[] pixels = new int[width * height];
        for (int y = 0; y < height; y++) {
            for (int x = 0; x < width; x++) {
                pixels[y * width + x] = matrix.get(x, y) ? 0xFF000000 : 0xFFFFFFFF;
            }
        }
        return pixels;
    }

    private static void there(String text, ErrorCorrectionLevel level, int size, boolean show) throws WriterException {
        Map<EncodeHintType, Object> hints = new EnumMap<>(EncodeHintType.class);
        hints.put(EncodeHintType.ERROR_CORRECTION, level);
        hints.put(EncodeHintType.MARGIN, 2);
        BitMatrix matrix = new QRCodeWriter().encode(text, BarcodeFormat.QR_CODE, size, size, hints);
        System.out.println("'" + text + "' " + level + " " + matrix.getWidth() + "x" + matrix.getHeight());
        if (show) {
            System.out.print(matrix.toString("##", "  "));
        }
        int[] pixels = picture(matrix);
        // Some dirt on the picture.
        for (int i = 0; i < size / 8; i++) {
            pixels[(size / 2 + i) * matrix.getWidth() + size / 2] = 0xFF808080;
        }
        try {
            Result result = new QRCodeReader().decode(new BinaryBitmap(new HybridBinarizer(
                new RGBLuminanceSource(matrix.getWidth(), matrix.getHeight(), pixels))));
            System.out.println("  read '" + result.getText() + "' " + result.getBarcodeFormat() + ", " + result.getResultPoints().length + " points, "
                + result.getNumBits() + " bits");
        } catch (ReaderException e) {
            System.out.println("  not read: " + e.getClass().getSimpleName());
        }
    }

    public static void main(String[] args) throws WriterException {
        there("12345678", ErrorCorrectionLevel.L, 29, true);
        there("HELLO WORLD", ErrorCorrectionLevel.Q, 100, false);
        there("https://example.org/a?b=c&d=e", ErrorCorrectionLevel.M, 200, false);
        there("Text that is quite long, with punctuation; and digits 1234567890, so that a higher version is needed. ".repeat(3), ErrorCorrectionLevel.H, 400, false);
        there("caf\u00e9", ErrorCorrectionLevel.L, 120, false);
        try {
            there("", ErrorCorrectionLevel.L, 10, false);
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
    }
}
