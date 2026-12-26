package app;

import io.nayuki.qrcodegen.DataTooLongException;
import io.nayuki.qrcodegen.QrCode;
import io.nayuki.qrcodegen.QrSegment;
import io.nayuki.qrcodegen.QrSegmentAdvanced;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.List;

/** Draws QR codes with letters. */
public class Main {
    private static void show(QrCode qr) {
        System.out.println("version " + qr.version + ", size " + qr.size + ", level " + qr.errorCorrectionLevel + ", mask " + qr.mask);
        for (int y = -1; y <= qr.size; y += 2) {
            StringBuilder line = new StringBuilder();
            for (int x = -1; x <= qr.size; x++) {
                boolean top = qr.getModule(x, y);
                boolean bottom = qr.getModule(x, y + 1);
                line.append(top ? bottom ? '#' : '"' : bottom ? '_' : ' ');
            }
            System.out.println(line);
        }
    }

    public static void main(String[] args) {
        show(QrCode.encodeText("Hello, world!", QrCode.Ecc.LOW));
        show(QrCode.encodeText("314159265358979323846264338327950288419716939937510", QrCode.Ecc.MEDIUM));
        show(QrCode.encodeText("DOLLAR-AMOUNT:$39.87 PERCENTAGE:100.00% OPERATIONS:+-*/", QrCode.Ecc.HIGH));
        List<QrSegment> parts = Arrays.asList(QrSegment.makeAlphanumeric("THE SQUARE ROOT OF 2 IS 1."),
            QrSegment.makeNumeric("41421356237309504880168872420969807856967187537694807317667973799"));
        show(QrCode.encodeSegments(parts, QrCode.Ecc.LOW));
        show(QrCode.encodeSegments(QrSegment.makeSegments("masks"), QrCode.Ecc.HIGH, 5, 5, 2, false));
        show(QrCode.encodeBinary("caf\u00e9".getBytes(StandardCharsets.UTF_8), QrCode.Ecc.QUARTILE));
        System.out.println(QrSegmentAdvanced.makeSegmentsOptimally("ABC 12345678901234 lower case", QrCode.Ecc.LOW, 1, 40).size());
        try {
            QrCode.encodeText("x".repeat(3000), QrCode.Ecc.LOW);
        } catch (DataTooLongException e) {
            System.out.println(e.getMessage());
        }
        try {
            QrSegment.makeNumeric("12a");
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
    }
}
