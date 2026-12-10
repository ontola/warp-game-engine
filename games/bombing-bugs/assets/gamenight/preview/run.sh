# Renders the store clip: five seconds of bots playing, HUD off, 960x540 at 30 fps.
# OUT=/some/folder sh run.sh   (from the repository root)
OUT=${OUT:?set OUT to a scratch folder}
mkdir -p $OUT/clip
./target/release/warp script games/bombing-bugs games/bombing-bugs/assets/gamenight/preview/clip.json --out $OUT
ffmpeg -y -framerate 30 -i $OUT/clip/f%04d.png -c:v libx264 -pix_fmt yuv420p -crf 23 -an games/bombing-bugs/assets/gamenight/preview.mp4
cp $OUT/clip/f0060.png $OUT/poster.png
