package app;

import java.nio.charset.StandardCharsets;
import org.apache.commons.codec.DecoderException;
import org.apache.commons.codec.EncoderException;
import org.apache.commons.codec.binary.Base32;
import org.apache.commons.codec.binary.Base64;
import org.apache.commons.codec.binary.Hex;
import org.apache.commons.codec.digest.MurmurHash3;
import org.apache.commons.codec.digest.XXHash32;
import org.apache.commons.codec.language.Caverphone2;
import org.apache.commons.codec.language.ColognePhonetic;
import org.apache.commons.codec.language.DoubleMetaphone;
import org.apache.commons.codec.language.Metaphone;
import org.apache.commons.codec.language.Nysiis;
import org.apache.commons.codec.language.RefinedSoundex;
import org.apache.commons.codec.language.Soundex;
import org.apache.commons.codec.net.URLCodec;

/** Finds names that sound alike, and writes bytes in letters. */
public class Main {
    public static void main(String[] args) throws DecoderException, EncoderException {
        String[] names = {"Robert", "Rupert", "Ashcraft", "Tymczak", "Pfister", "Honeyman", "Schmidt", "Smith", "Thompson", "Knight", "Xavier", "Wright"};
        Soundex soundex = new Soundex();
        RefinedSoundex refined = new RefinedSoundex();
        Metaphone metaphone = new Metaphone();
        DoubleMetaphone twice = new DoubleMetaphone();
        ColognePhonetic cologne = new ColognePhonetic();
        Caverphone2 caverphone = new Caverphone2();
        Nysiis nysiis = new Nysiis();
        for (String name : names) {
            System.out.println(name + " " + soundex.encode(name) + " " + refined.encode(name) + " " + metaphone.encode(name) + " "
                    + twice.doubleMetaphone(name) + "/" + twice.doubleMetaphone(name, true) + " " + cologne.colognePhonetic(name) + " "
                    + caverphone.encode(name) + " " + nysiis.encode(name));
        }
        System.out.println(soundex.difference("Robert", "Rupert") + " " + cologne.isEncodeEqual("Meyer", "Maier") + " " + metaphone.isMetaphoneEqual("Night", "Knight"));
        for (String text : new String[] {"", "f", "fo", "foo", "The quick brown fox jumps over the lazy dog, twice."}) {
            byte[] bytes = text.getBytes(StandardCharsets.UTF_8);
            String b32 = new Base32().encodeToString(bytes);
            String b64 = Base64.encodeBase64String(bytes);
            System.out.println(b32 + " " + b64 + " " + Hex.encodeHexString(bytes));
            System.out.println(new String(new Base32().decode(b32), StandardCharsets.UTF_8).equals(text) + " "
                    + new String(Base64.decodeBase64(b64), StandardCharsets.UTF_8).equals(text) + " " + Integer.toHexString(MurmurHash3.hash32x86(bytes)));
            XXHash32 xx = new XXHash32();
            xx.update(bytes, 0, bytes.length);
            System.out.println(Long.toHexString(xx.getValue()));
        }
        System.out.println(new String(Hex.decodeHex("4a6f73".toCharArray()), StandardCharsets.UTF_8));
        try {
            Hex.decodeHex("4a6".toCharArray());
        } catch (DecoderException e) {
            System.out.println(e.getMessage());
        }
        try {
            Hex.decodeHex("4x".toCharArray());
        } catch (DecoderException e) {
            System.out.println(e.getMessage());
        }
        System.out.println(new URLCodec().encode("a b&c=d/e") + " " + new URLCodec().decode("a+b%26c"));
    }
}
