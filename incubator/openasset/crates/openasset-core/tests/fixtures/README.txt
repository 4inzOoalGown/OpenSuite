Synthetic audio fixtures for the format tests. Made for this project and released with it under Apache-2.0.

tone.flac  1 s, 8000 Hz, mono, 16 bit, 440 Hz sine. Tags TITLE "Synthetic Tone", ARTIST "OpenAsset Tests", GENRE "Test".
           Encoded with flac 1.4.3 from a WAV file written by a short Python script (sine samples, amplitude 0.5).
tone.mp3   The same WAV encoded with LAME 3.100: lame -b 32 --resample 8 --tt "Synthetic Tone" --ta "OpenAsset Tests" --tg Blues
           (MPEG-2.5 layer III, 8000 Hz, mono).

All other test files (PNG, JPEG with EXIF, WebP, TIFF, WAV, OBJ/MTL, STL, glTF/GLB, broken files) are generated at test time
in temporary folders by tests/common/mod.rs.
