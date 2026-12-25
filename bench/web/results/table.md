# Kernels in WebAssembly

Made by `table.mjs` from `results.json`. Node v22.24.0 with V8 12.4.254.21-node.57, on Intel(R) Xeon(R) Processor @ 2.10GHz. Times are milliseconds, and each is the median of the calls after the first one.

"–" stands for something that the kernel or its package cannot do, "failed" for an error or a crash, and ✗ for a wrong volume. The kernels with a star work on triangles, with 128 segments to a circle, so they do a smaller job.

## After warm-up

| Case | Heartwood | OCCT 8, occt-wasm | OCCT 7, opencascade.js | brepkit | solidcore, formcad | Golf | springrep | truck | Manifold* | JSCAD* |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| C1 | 0.053 | 3.30 | 21.7 | 2.01 | 3.66 | 4.08 | 0.914 | failed | 2.50 | 5.00 |
| C2 | 0.151 | 4.56 | 37.3 | 3.77 | 4.83 | 5.99 | 0.993 | failed | 0.149 | 0.124 |
| C3 | 0.129 | 2.77 | 18.4 | 2.56 | 4.43 | 7.84 | 1.27 | failed | 0.115 | 0.094 |
| C4/N4/multi | 0.378 | 24.4 | 180 | 9.24 | 81.3 | 43.6 | 4.36 | – | 50.2 | 1249 |
| C4/N10/seq | 4.15 | 1568 | 7765 | 1095 | 1170 | 2173 | 397 | failed | 6830 | > 60 s |
| C4/N10/multi | 2.12 | 140 | 974 | 42.0 | 1180 | 194 | 29.3 | – | 347 | > 60 s |
| C4/N32/multi | 23.9 | 1953 | 12799 | 454 | > 60 s | 2862 | 1508 | – | 5848 | > 60 s |
| C5 | 0.396 | 374 | 2108 | 217 | > 60 s | 456 | 196 | – | 495 | > 60 s |
| C6/common | 0.127 | 9.68 | 47.7 | 5.27 | 13.1 | 9.16 | 2.12 | failed | 5.47 | 23.8 |
| C6/fuse | 0.161 | 10.5 | 51.4 | 6.01 | 13.0 | 10.3 | 2.05 | failed | 7.11 | 81.8 |
| C7 | 0.357 | 33.0 | 483 ✗ | 9.77 | 31.0 | 34.9 | 23.5 | failed | 5.73 | 83.0 |
| C8/sphere-box | 0.113 | 5.06 | 33.3 | 3.71 | 17.5 | 4.19 | 1.04 | failed | 9.38 | 2130 |
| C8/sphere+sphere | 0.093 | 12.2 | 52.0 | 3.70 | 91.9 | 15.2 | 0.658 | failed | 21.0 | 12638 |
| C8/cone-cylinder | 0.277 | 45.5 | 325 | 9.40 | 24.4 | 20.6 | 29.6 | failed | 6.14 | 108 |
| C8/torus-box | 0.081 | 3.81 | 22.3 | 2.66 | 24.8 | 29.1 | 0.828 | failed | – | – |
| C9/L2/multi | 9.26 | 262 | 1938 | 253 | 748 | 552 | 117 | – | 20.5 | 34.3 |
| C9/L3/multi | 198 | 8591 | > 60 s | > 60 s | > 60 s | > 60 s | 6659 | – | 517 | 8169 |
| C10/coincident-wall | 0.071 | 4.47 | 28.4 | 8.17 | 12.9 | 6.42 | 1.69 | failed | 8.71 | 30.2 |
| C23/H50/build | 2.26 | 519 | 2722 | 411 | 527 | 646 | 148 | failed | 1374 | 7541 |
| C23/H200/build | 14.4 | 6904 | > 60 s | 4853 | 6898 | 10382 | 1934 | failed | 13839 | > 60 s |
| C26/grid3 | 4.31 | 67.5 | 318 | 115 | 164 | 299 | 33.8 | – | 11.5 | 1.26 |
| C26/wall6 | 5.57 | 65.8 | 423 | 121 | 265 | 386 | 49.9 | – | 8.32 | 1.98 |
| C15/plate32 | 11.0 | > 60 s | > 60 s | 483 | > 60 s | > 60 s | 809 | – | – | – |
| C15/ball | 1.06 | 50.9 | 160 | 35.6 | 45.9 | 250 | 20.5 | failed | – | – |
| C15/ring | 0.904 | 68.7 | 198 | 20.5 | 36.2 | 304 | 20.0 | failed | – | – |
| C16/mass/plate32 | 0.164 | 147 | 483 | 154 | > 60 s | 451 | 63.9 | – | 3.82 | > 60 s |
| C17/export | 3.19 | 1061 | > 60 s | 24.8 | > 60 s | 17.3 | 56.4 | – | – | – |
| C17/import | 16.7 | 3304 | > 60 s | 45.0 | > 60 s | 481 | 249 | – | – | – |

## How many times longer than Heartwood

| Kernel | Cases that both do | After warm-up, mean | Least | First call, mean | Least |
| --- | ---: | ---: | ---: | ---: | ---: |
| OCCT 8, occt-wasm | 27 | 88.4 | 11.8 | 15.3 | 3.02 |
| OCCT 7, opencascade.js | 23 | 445 | 73.8 | 32.1 | 4.77 |
| brepkit | 27 | 42.8 | 2.70 | 12.8 | 2.09 |
| solidcore, formcad | 21 | 119 | 31.9 | 17.2 | 5.38 |
| Golf | 26 | 122 | 5.42 | 19.3 | 2.69 |
| springrep | 28 | 26.9 | 6.57 |  |  |
| truck |  |  |  |  |  |
| Manifold* | 22 | 40.4 | 0.889 | 5.22 | 0.289 |
| JSCAD* | 16 | 99.6 | 0.293 | 9.33 | 0.230 |

The means are geometric.

## The first call

| Case | Heartwood | OCCT 8, occt-wasm | OCCT 7, opencascade.js | brepkit | solidcore, formcad | Golf | Manifold* | JSCAD* |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| C1 | 11.2 | 56.4 | 83.8 | 96.7 | 82.9 | 60.0 | 9.13 | 29.2 |
| C2 | 14.9 | 45.9 | 89.7 | 97.2 | 80.4 | 58.4 | 4.32 | 3.91 |
| C3 | 14.7 | 44.4 | 70.0 | 93.3 | 85.8 | 80.5 | 4.26 | 3.38 |
| C4/N4/multi | 14.9 | 83.1 | 260 | 114 | 207 | 107 | 73.4 | 1412 |
| C4/N10/seq | 21.7 | 1715 | 8221 | 1702 | 1501 | 2882 | 6991 | > 60 s |
| C4/N10/multi | 16.7 | 234 | 1167 | 172 | 1384 | 479 | 408 | > 60 s |
| C4/N32/multi | 58.3 | 2181 | 13175 | 833 | > 60 s | 3621 | 5911 | > 60 s |
| C5 | 1.03 | 372 | 1701 | 255 | > 60 s | 486 | 499 | > 60 s |
| C6/common | 13.0 | 73.0 | 128 | 90.8 | 113 | 67.5 | 15.9 | 46.3 |
| C6/fuse | 13.2 | 78.6 | 127 | 96.5 | 121 | 78.9 | 18.3 | 154 |
| C7 | 17.2 | 131 | 427 ✗ | 109 | 183 | 107 | 15.1 | 159 |
| C8/sphere-box | 14.3 | 65.0 | 104 | 98.7 | 123 | 52.7 | 20.9 | 1643 |
| C8/sphere+sphere | 11.6 | 79.5 | 130 | 90.2 | 239 | 88.4 | 35.6 | 10521 |
| C8/cone-cylinder | 18.6 | 140 | 514 | 110 | 139 | 91.0 | 16.1 | 194 |
| C8/torus-box | 11.4 | 63.9 | 89.6 | 97.7 | 168 | 106 | – | – |
| C9/L2/multi | 32.8 | 411 | 2064 | 535 | 953 | 1139 | 52.6 | 59.0 |
| C9/L3/multi | 310 | 9937 | > 60 s | > 60 s | > 60 s | > 60 s | 575 | 8309 |
| C10/coincident-wall | 0.378 | 16.5 | 41.8 | 22.8 | 67.6 | 11.0 | 13.9 | 55.7 |
| C23/H50/build | 21.1 | 788 | 3003 | 1031 | 754 | 1410 | 1431 | 6305 |
| C23/H200/build | 41.8 | 7316 | > 60 s | 5706 | 8499 | 11289 | 13510 | > 60 s |
| C26/grid3 | 25.7 | 151 | 443 | 228 | 310 | 900 | 22.7 | 11.3 |
| C26/wall6 | 26.4 | 135 | 605 | 265 | 440 | 1098 | 21.1 | 14.9 |
| C15/plate32 | 42.3 | > 60 s | > 60 s | 620 | > 60 s | > 60 s | – | – |
| C15/ball | 14.2 | 76.6 | 208 | 65.5 | 91.4 | 302 | – | – |
| C15/ring | 15.3 | 83.4 | 248 | 38.4 | 88.1 | 366 | – | – |
| C16/mass/plate32 | 1.59 | 147 | 506 | 195 | > 60 s | 456 | 7.77 | > 60 s |
| C17/export | 9.86 | 1158 | > 60 s | 41.0 | > 60 s | 26.5 | – | – |
| C17/import | 49.4 | 3311 | > 60 s | 103 | > 60 s | 525 | – | – |

## Download and start

The module and the scripts that start it, in megabytes, as the packages have them. The start is the time until the kernel can be called, with the files on the disk.

| Kernel | Raw | gzip | Brotli | Start, ms |
| --- | ---: | ---: | ---: | ---: |
| Heartwood | 3.76 | 1.35 | 0.98 | 13.3 |
| OCCT 8, occt-wasm | 21.77 | 6.96 | 4.68 | 80.2 |
| OCCT 7, opencascade.js | 50.71 | 13.92 | 9.63 | 3081 |
| brepkit | 14.43 | 5.15 | 3.63 | 43.9 |
| solidcore, formcad | 83.30 | 23.60 | 12.52 | 160 |
| Golf | 20.71 | 7.62 | 5.12 | 78.8 |
| Manifold* | 0.69 | 0.25 | 0.19 | 15.5 |
| JSCAD* | 0.25 | 0.06 | 0.05 | 57.2 |

## Memory of the module

Megabytes that the module holds after it has started, and after a case with all its repeats.

| Kernel | Start | C1 | C4/N32/multi | C9/L3/multi | C15/plate32 | C17/import |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Heartwood | 1.31 | 1.31 | 13.89 | 33.29 | 45.55 | 16.25 |
| OCCT 8, occt-wasm | 134.22 | 134.22 | 134.22 | 193.33 |  | 134.22 |
| OCCT 7, opencascade.js | 104.86 | 104.86 | 125.83 |  |  |  |
| brepkit | 1.51 | 1.57 | 35.85 |  | 44.76 | 38.14 |
| solidcore, formcad | 2.62 | 3.15 |  |  |  |  |
| Golf | 1.70 | 6.95 | 326.17 |  |  | 442.43 |
| Manifold* | 16.78 | 41.94 | 1098.25 | 41.94 | – | – |
