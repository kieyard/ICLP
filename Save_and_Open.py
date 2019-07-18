'''def SaveFile(File_Name, Layer_name, Layer_Data):
	File = open("/files/" + File_Name + "/" + Layer_name + "txt","w")
	File.write(Layer_Data)
	File.close()
'''

import os, sys

def SaveFile(File_Name, Layer_name, Layer_Data):
	dir_path = os.path.dirname(os.path.realpath(__file__))
	#print (dir_path)

	if not os.path.isdir(dir_path + "/files/" + File_Name):
		os.makedirs(dir_path + "/files/" + File_Name, True)

	File = open(dir_path + "/files/" + File_Name + "/" + Layer_name + ".txt","w")
	#print ("file open")
	File.write(str(Layer_Data))
	#print ("data added")
	File.close()
	#print("file closed")

	#with open("/files/" + File_Name + "/" + Layer_name + ".txt", 'w') as file_to_write:
	#	file_to_write.write(str(Layer_Data))

def LoadFile(File_Name, Layer_name):
	Layer_Data = []
	dir_path = os.path.dirname(os.path.realpath(__file__))

	if not os.path.isdir(dir_path + "/files/" + File_Name):
		print("Error: File Doesn't Exist")

	File = open(dir_path + "/files/" + File_Name + "/" + Layer_name + ".txt","r")
	#print ("file open")
	for data in File:
		Layer_Data.append(data)
	print (Layer_Data)
	File.close()
	#print("file closed")